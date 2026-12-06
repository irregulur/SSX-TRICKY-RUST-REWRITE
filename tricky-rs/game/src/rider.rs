//! Snowboarder physics. Plain functions over plain data so the same code runs in the game and
//! in the headless self-test. Bevy space: metres, seconds, Y up.
//!
//! The speeds, gravity, drag, turning, jump and rotation numbers are the original game's.

use crate::collide::CollisionWorld;
use crate::rails::Rails;
use crate::trickdata::{RiderData, COMBOS, RIDERS};
use crate::score::{Score, ScoreCall};
use glam::Vec3;
use crate::surface::SURFACE_TABLE;
use crate::orient::{self, Orient};
pub mod wipeout;
pub mod ground_tick;
pub mod control_tick;
mod vf7;
pub use wipeout::{Wipe, course_points};

// The numbers below are the original game's (SLUS_203.26), converted from its cm and 60 Hz ticks to metres and
// seconds; each says where it is read (row E8i).
/// gravity in the air, m/s²: gentle on the way up, hard on the way down (`Air_IntegrateRK4` 0x12b340, crate::air)
pub const GRAVITY_RISING: f32 = -crate::air::GRAVITY_RISING * 0.01;
pub const GRAVITY_FALLING: f32 = -crate::air::GRAVITY_FALLING * 0.01;
/// The ground spring's band per surface (m): sunk deeper than d1 it pushes back fully, d2 is how far a
/// board can sink (powder 15-35 cm). `SurfaceTable_Init` 0x256188 words [7] and [8] (crate::surface), cm → m.
pub const SURF_BAND: [(f32, f32); 20] = {
    let mut t = [(0.0, 0.0); 20];
    let mut i = 0;
    while i < 20 {
        t[i] = (SURFACE_TABLE[i][7] * 0.01, SURFACE_TABLE[i][8] * 0.01);
        i += 1;
    }
    t
};
/// the speed limit on the snow and while boosting, m/s (`cBoarder::vf7` 0x117198: 2788.8394 cm/s; boosting with
/// the meter above 0, 0.33362994, 0.66599226 or with a speed-boost pickup 2932.43, 3072.1418, 3347.2222)
pub const SPEED_CAP: f32 = 2788.8394 * 0.01;
pub const BOOST_CAPS: [f32; 3] = [2932.43 * 0.01, 3072.1418 * 0.01, 3347.2222 * 0.01];
/// once the boost stops the limit comes back down 3.472222 cm/s a tick (`cBoarder::vf7` 0x117198), in m/s²
pub const CAP_DECAY: f32 = 3.472222 * 60.0 * 0.01;
/// STANDIN: our AI's corner-speed estimate (m/s², about g·tan(58.3°·0.905)), for the game's AI path following (G4)
pub const TURN_ACCEL: f32 = 17.1;
/// a spin's rate with no wind-up (rad/s), for the TRICKY_TRICKTEST self-test's timing only; the game's rates are
/// `Takeoff_SetSpinRates` 0x126e30
pub const AIR_SPIN: f32 = 4.63;
/// the smallest jump, m/s (`JumpControl_Update` 0x1046e4: 630.8786 cm/s)
pub const JUMP_MIN: f32 = 630.8786 * 0.01;
/// seconds of boost in a full meter: holding boost drains 0.000750150706 (0x3a44a5c3) a tick (`Boarder_UpdateBoost` 0x11d218)
pub const BOOST_SECONDS: f32 = 1.0 / (f32::from_bits(0x3a44_a5c3) * 60.0);
// STANDIN: one sphere round the body for walls, for the game's collision spheres and `Boarder_WallCollide` probes
pub const BODY_RADIUS: f32 = 0.45;
/// how close (m) the board has to pass to a rail, while in the air, to lock on
/// STANDIN: our reach, for the game's rail capture test (`Rail_TryCapture`)
pub const RAIL_REACH: f32 = 0.9;
/// how fast the board turns on a rail when steered (rad/s)
/// a quarter turn on a rail is its 15-frame clip: 28 ticks (`RailSlideControl_CommitQuarterTurn` 0x107730)
pub const RAIL_TWIST: f32 = std::f32::consts::FRAC_PI_2 / (28.0 / 60.0);
// ---- scoring: the score object's own functions (`score.rs`, checked bit for bit) on `Rider::sc`.
/// leaving a rail switch or fakie: the next air trick × 1.3 (`Score_StartTrickChain` 0x156618)
pub const SWITCH_BONUS: f32 = f32::from_bits(0x3fa6_6666);
/// a full meter gives this long to do uber tricks (`Score_StartGrab` 0x155ee8 and 0x156050 set it to 20.0)
pub const UBER_SECONDS: f32 = 20.0;

/// The original's surface table (`SurfaceTable_Init` 0x256188, crate::surface), by the patch's surface type:
/// gravity (cm/s^2), drag (linear, v^2, v^3 with v in 10 m/s), side grip, most lean (degrees), the speed the
/// rider pushes himself to (km/h) and how hard: words [0..=5], [11], [12]. Rows: 0 off the course, 1 groomed
/// snow, 2 second-line snow, 3 powder, 4 deep powder, 5 ice, 6 structures, 9 rock and concrete, 13 metal,
/// 18 show-off ramps.
pub const SURFACES: [[f32; 8]; 20] = {
    let mut t = [[0.0; 8]; 20];
    let mut i = 0;
    while i < 20 {
        let r = &SURFACE_TABLE[i];
        t[i] = [r[0], r[1], r[2], r[3], r[4], r[5], r[11], r[12]];
        i += 1;
    }
    t
};

/// The rest of the surface table: how far above the snow (cm) the board may be before it is in
/// the air, and how hard the snow damps the board's bounce (1/s): words [6] and [9]. Indexed like `SURFACES`.
pub const SURF_EXTRA: [[f32; 2]; 20] = {
    let mut t = [[0.0; 2]; 20];
    let mut i = 0;
    while i < 20 {
        t[i] = [SURFACE_TABLE[i][6], SURFACE_TABLE[i][9]];
        i += 1;
    }
    t
};

/// One axis of rotation in the air (`SpinState_Update`): rate, the band it is held in, and the
/// largest error the auto-complete may still use.
#[derive(Clone, Copy, Default)]
pub struct Axis { pub w: f32, pub hi: f32, pub lo: f32, pub floor: f32, pub emax: f32 }
impl Axis {
    pub fn start(w0: f32) -> Self { Self { w: 0.0, hi: w0, lo: 0.3 * w0, floor: w0.abs().min(1.396), emax: std::f32::consts::TAU } }
    /// The stick is let go for the first time: the rotation may slow to nothing but never reverse.
    pub fn let_go(&mut self) {
        if self.hi < 0.0 { self.hi = 0.0 } else { self.lo = 0.0 }
        self.floor = 0.0;
        self.emax = std::f32::consts::TAU;
    }
    pub fn step(&mut self, dir: f32, complete: bool, gain: f32, shrink: f32, dt: f32, err: impl Fn(f32) -> f32) -> f32 {
        let side = (self.hi + self.lo).signum();
        if !complete {
            let t = dir * (self.hi + self.lo).abs();
            self.w += (t - self.w).clamp(-75.0 * dt, 75.0 * dt);
        } else {
            let e = err(side);
            self.emax = self.emax.min(e.abs());
            self.w = gain * e.clamp(-self.emax, self.emax);
        }
        self.hi *= shrink;
        self.lo *= shrink;
        if side > 0.0 { self.hi = self.hi.max(self.floor); self.lo = self.lo.max(self.floor); }
        else if side < 0.0 { self.hi = self.hi.min(-self.floor); self.lo = self.lo.min(-self.floor); }
        self.w = self.w.clamp(self.lo.min(self.hi), self.lo.max(self.hi));
        self.w * dt
    }
}

/// A rider's attributes as fractions (0 to 1), as the game's formulas use them.
#[derive(Clone, Copy)]
pub struct Stats { pub edging: f32, pub speed: f32, pub stability: f32, pub tricks: f32, pub jump: f32, pub windup: f32, pub weight: f32, pub alpine: bool,
    /// board class (0 BX, 1 freestyle, 2 alpine) and the meter-leak attribute (not in our tables yet: 0.5)
    pub kind: u8, pub meter_leak: f32,
    /// the fixed gate-start stat (stat byte 7, the same on every board): how fast the rider winds
    /// up in the gate and pushes out
    pub gate: f32,
    /// the game's 16 stat bytes (stats+0x0e..0x1d, `crate::stats`), as `Career_SetupPlayerRider` 0x16a9d8 leaves them:
    /// the ground tick reads speed, edging, grip and the cubic term from them, the jump its stat byte
    pub bytes: [u8; 16],
    /// stats+0x60, the rider's body scale (`crate::stats::SCALE`): the ground probe starts `scale · lean` to the side
    pub scale: f32 }
impl Default for Stats {
    /// STANDIN: a neutral rider for tests: the bytes are our fractions as bytes, for the game's career (row G3), and
    /// a body scale of 1 (no rider's)
    fn default() -> Self {
        let mut bytes = [0u8; 16];
        for (i, f) in [(crate::stats::SPEED, 0.5), (crate::stats::EDGING, 0.5), (crate::stats::GRIP, 0.5), (crate::stats::CUBIC, 0.5), (crate::stats::JUMP, 0.75), (crate::stats::STABILITY, 0.5), (crate::stats::LEAK, 0.5), (crate::stats::METER, 0.5), (crate::stats::WINDUP, 0.75), (crate::stats::START, 0.7)] {
            bytes[i] = stat_byte(f);
        }
        Self { edging: 0.5, speed: 0.5, stability: 0.5, tricks: 0.5, jump: 0.75, windup: 0.75, weight: 75.0, alpine: false, kind: 1, meter_leak: 0.5, gate: 0.7, bytes, scale: 1.0 }
    }
}
impl Stats {
    /// A new rider or a fully trained one, on the chosen board: the game's own mix of 80% rider
    /// and 20% board.
    /// `training` 0..1: from the character's starting attributes to its caps (career points / 240
    /// fill every bar in the original; computer riders gain a quarter of the player's points).
    pub fn of(d: &RiderData, training: f32, board: &crate::trickdata::Board) -> Self {
        let t = training.clamp(0.0, 1.0);
        let f = |v: (u8, u8), g: usize| (0.8 * (v.0 as f32 + (v.1 as f32 - v.0 as f32) * t) + 0.2 * board.bonus[g] as f32) / 100.0;
        // the game's stat bytes (`Career_SetupPlayerRider` 0x16a9d8). STANDIN: each group's level is our training
        // fraction between its start and its cap, for the career's level bytes (row G3)
        let bytes = crate::trickdata::RIDERS.iter().position(|r| r.name == d.name).map_or([0; 16], |i| {
            let lvl = |v: (u8, u8)| (v.0 as f32 + (v.1 as f32 - v.0 as f32) * t).round() as u8;
            crate::stats::player_bytes(&crate::stats::BASE[i], &crate::stats::CAPS[i], board.bonus, [lvl(d.edging), lvl(d.speed), lvl(d.stability), lvl(d.tricks)], false)
        });
        let scale = crate::trickdata::RIDERS.iter().position(|r| r.name == d.name).map_or(1.0, |i| crate::stats::SCALE[i]);
        Self { edging: f(d.edging, 0), speed: f(d.speed, 1), stability: f(d.stability, 2), tricks: f(d.tricks, 3), bytes, scale,
               jump: d.jump as f32 / 100.0, windup: d.windup as f32 / 100.0, weight: d.weight as f32, alpine: board.kind == 2, kind: board.kind, meter_leak: 0.5,
               gate: match d.name { "Kaori" | "Marisol" => 0.80, "Luther" => 0.64, "Mac" => 0.85, "Moby" | "Seeiah" => 0.75, "Zoe" => 0.82, "JP" => 0.88, _ => 0.70 } }
    }
    /// The player's rider from the career: each group's fraction is the rider's level (the career record's +0xc..+0xf,
    /// as `Career_SetupPlayerRider` reads them for the stat bytes) mixed 80% with the board's 20%, the same mix the
    /// stat bytes are made with
    pub fn of_levels(d: &RiderData, levels: [u8; 4], board: &crate::trickdata::Board) -> Self {
        let mut s = Self::of(d, 0.0, board);
        let f = |g: usize| (0.8 * levels[g] as f32 + 0.2 * board.bonus[g] as f32) / 100.0;
        (s.edging, s.speed, s.stability, s.tricks) = (f(0), f(1), f(2), f(3));
        s
    }
    /// A computer rider from the career: `Career_SetupAIRider`'s groups, each the base bytes' average moved toward 100
    /// by a quarter of the rival value (at most all the way), with no board
    pub fn of_rival(d: &RiderData, rider: usize, value: i32, board: &crate::trickdata::Board) -> Self {
        let mut s = Self::of(d, 0.0, board);
        let avg = crate::stats::average_groups(&crate::stats::BASE[rider]);
        let f = |g: usize| {
            let a = avg[g] as f32;
            let frac = if avg[g] == 100 { 0.0 } else { (value as f32 * 0.25 / (100.0 - a)).min(1.0) };
            (a + frac * (100.0 - a)) / 100.0
        };
        (s.edging, s.speed, s.stability, s.tricks) = (f(0), f(1), f(2), f(3));
        s
    }
    pub fn drag_linear(&self) -> f32 { if self.alpine { 0.7076 - 0.3020 * self.speed } else { 1.0650 - 0.3085 * self.speed } }
    pub fn drag_cubic(&self) -> f32 { 1.2848 - 0.2904 * self.speed }
    pub fn push(&self) -> f32 { if self.alpine { 1.2050 + 0.3050 * self.speed } else { 0.7381 + 0.2769 * self.speed } }
    pub fn brake(&self) -> f32 { 1.7513 * (0.615 + 0.918 * self.edging) }
    pub fn spin_scale(&self) -> f32 { 0.5449 + 0.6742 * self.tricks }
    pub fn spin_decay(&self) -> f32 { (0.99301 + 0.00201 * self.tricks).powi(60) }
    pub fn wind_time(&self) -> f32 { 1.0 / (2.0005 * crate::boarder::windup_factor(self.bytes[crate::stats::WINDUP])) }
    pub fn jump(&self, crouch: f32, speed: f32) -> f32 {
        // `Jump_ApplyImpulse` 0x1284e0, in m/s: S = 0.8809335·v + 24.678448 cm/s below 993.4801 cm/s, else 899.86835
        let by_speed = if speed < 9.934801 { 0.24678448 + 0.8809335 * speed } else { f32::from_bits(0x4460_f793) * 0.01 };
        JUMP_MIN.max(crouch * crouch * (0.09851468 + 0.7870027 * self.jump) * by_speed)
    }
    /// how far from upright (radians) a landing can be
    pub fn crash_pitch(&self) -> f32 { 2.684 / (2.0408 - 1.0374 * self.stability) }
    pub fn meter(&self) -> f32 { 0.9788 + 0.3597 * self.tricks }
    /// what a collision with another rider goes by
    pub fn mass(&self) -> f32 { self.weight * (self.stability * 2.1458 + 0.796) }
}

#[derive(Clone, Copy, Default)]
pub struct Input {
    /// -1 = left, +1 = right
    pub steer: f32,
    pub tuck: bool,
    pub brake: bool,
    pub jump: bool,
    /// in the air: +1 = front flip, -1 = back flip
    pub flip: f32,
    /// in the air: the shoulder buttons held (L1 = 1, R1 = 2, L2 = 4, R2 = 8); each combination is a grab
    pub grab: u8,
    /// in the air while holding a grab: tweak it, or turn it into an uber trick when the meter allows
    pub tweak: bool,
    pub boost: bool,
    /// a computer rider's wind-up stick, apart from its steering (None: the stick is the steering)
    pub wind: Option<f32>,
    /// a computer rider's analog crouch stick from `AIComputer_RideLine` (`0x1375c8`, None: digital `tuck`)
    pub crouch: Option<f32>,
    /// a computer rider's analog brake stick from `AIComputer_RideLine` (`0x1375c8`, None: digital `brake`)
    pub brake_amt: Option<f32>,
    /// the reset button (action 0x25, `BTNMAP` select) pressed this tick
    pub reset: bool,
}

/// What the rider's control states read of the race around it (`CruiseControl_LookBack` 0x1033d0,
/// `Ride_AITauntCheck` 0x103660). The race keeps it in the rider; the app hands it in each tick (row G5h).
#[derive(Clone, Copy, Debug, Default)]
pub struct RaceSeat {
    /// how many riders race (gApp+0x730 → +0x1c → +0x88)
    pub riders: usize,
    /// this rider's place in the race's list (rider+0x460)
    pub me: usize,
    /// the pair records, rider+0x40 + 0x20 × k: [0] the distance to rider k (cm), [1] its bearing (+0x44), as
    /// `hit::pair_distances` makes them
    pub pairs: [[f32; 2]; 8],
    /// the grudge: rider+0x118 on, +0x120 against whom, +0x124 the level, +0x128 cooled
    pub grudge: crate::aicomp::GrudgeOf,
}

/// What a rider asks of the audio object (`DAT_00343050`): the app's announcer runs it
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RiderSpeech {
    /// `Score_AnnounceTrick` 0x157088 for the focus player: `Speech_AnnounceTrick` 0x232498 (the id, the points of
    /// `Score_CalcPoints` 0x155440) when [`crate::score::announce_speaks_trick`], else `Speech_OnTrickLanded` 0x2333e0
    Trick { id: [u32; 2], repeat: u32, points: i32 },
    /// `Sfx_OnWipeout` 0x2181e8 from `Boarder_Wipeout` 0x11d830, with `Score_GetMultiplier` 0x155410 (the level)
    Wipeout(f32),
    /// `Sfx_OnBoost` 0x2197d8: boost pressed with no meter
    BoostEmpty,
    /// `Audio_TrickyTrigger` 0x21c610 from `Boarder_AddMeter` 0x11b018: over the line or not (+0x418), the ubers
    /// done (+0x58a8, the score's +0x88)
    Tricky { finished: bool, ubers: i32 },
    /// `Speech_OnTenSecondsLeft` 0x233ff0 from `cHUDOverlay::Update` 0x1a1f18 (the show-off's last ten seconds)
    TenSecondsLeft,
    /// `Speech_OnAirTime` 0x233448: an uber trick landed while Tricky (from `AirMotion_Update` at 0x109170)
    AirTime,
    /// `Sfx_OnAirEnter` 0x2174f8's speech: `Speech_OnAirEnter` 0x233950(rider, kind) with the flight's predicted time
    /// `air` (+0x57f4) over 5, then `Speech_OnAirNearby` 0x235170(rider, kind); `up` the velocity's third word (cm/s)
    AirEnter { kind: u32, air: f32, up: f32 },
    /// `Sfx_OnRiderReset` 0x218eb0's `Speech_OnRiderReset` 0x233a18 (the rider put back on the course)
    Reset,
    /// shoved by another rider (`Boarder_RiderCollisions` 0x123fc8's shove, at 0x124898): `Speech_OnRiderCollision`
    /// 0x233cb8(this rider)
    Shoved,
    /// `Rivals_StartGrudge` 0x11ecf8's level-2 grudge against rider `at` (race index): `Speech_OnGrudge` 0x2336b8
    Grudge { at: u32 },
    /// `Boarder_RiderHit` 0x124920's stumble or knock-down by rider `by` (race index): `Speech_RiderHitLine`
    /// 0x234d00(the other, this rider, `which`: not a shove, `crash`: knocked down), and for a knock-down
    /// `Speech_OnRiderHit` 0x233858(this rider, the other)
    Hit { by: u32, which: bool, crash: bool },
    /// `Boarder_PlayCelebrate` 0x128150's `Speech_Celebrate` 0x235298(the celebration's amount, rider)
    Celebrate(f32),
    /// `Boarder_PlayDisappointed` 0x127e80's `Speech_Disappointed` 0x235468(rider)
    Disappointed,
    /// `Boarder_Stumble` 0x124dd0's `Speech_OnStumble` 0x235398(rider, fast)
    Stumble { fast: bool },
    /// `Ride_AITauntCheck` 0x103660's `Speech_OnAITaunt` 0x234f68(this rider, `Race_GetRider`(`at`), race index)
    AiTaunt { at: u32 },
    /// `Sfx_OnTrickBookDone` 0x2190f0 from `Score_TrickBookCheck` 0x1579e0 (row C15b): three chimes at 250/500/750 ms.
    TrickBookDone,
}

#[derive(Clone)]
pub struct Rider {
    pub pos: Vec3,
    pub vel: Vec3,
    /// heading around world Y; forward is (-sin yaw, 0, -cos yaw)
    pub yaw: f32,
    pub grounded: bool,
    pub normal: Vec3,
    pub charge: f32,
    pub air_time: f32,
    pub spawn: (Vec3, f32),
    pub safe: (Vec3, f32),
    pub safe_timer: f32,
    /// the safe spot is kept by the course (the AI path network), not by the rider
    pub safe_external: bool,
    /// the game's heading for the safe spot, when the host keeps it where the game's reset places the rider
    /// (`aiglue::reset_place`; row G20c3b5): the respawn there is at that heading (`respawn_heading`)
    pub safe_heading: Option<f32>,
    pub respawns: u32,
    /// grinding: (rail index, distance along it, signed speed along it)
    pub rail: Option<(usize, f32, f32)>,
    pub rail_cooldown: f32,
    /// what the controls were on the last step (the pose follows it)
    pub input: Input,
    // ---- tricks
    /// signed turns of spin and flip made since leaving the snow (radians)
    pub spin: f32,
    pub flip: f32,
    pub flip_dir: f32,
    /// wind-up before a jump (-1..1) for spin and flip, and the rotation rates the jump started with
    pub wind: f32,
    pub wind_flip: f32,
    /// the speed limit right now (it lags behind when a boost ends)
    pub cap: f32,
    pub steer: f32,
    pub grab: u8,
    /// seconds the current grab has been held, which grabs have counted this jump, which were tweaked
    pub grab_hold: f32,
    /// a grab let go of, still playing out its clip: (grab, frame)
    pub grab_out: Option<(u8, f32)>,
    pub grab_done: [bool; 16],
    pub grab_tweaked: [bool; 16],
    pub ubers_done: u8,
    pub switch_takeoff: bool,
    pub from_rail: bool,
    /// seconds left in which uber tricks can be done
    pub uber_timer: f32,
    pub stats: Stats,
    pub data: &'static RiderData,
    /// surface-table row of the snow under the board (`rider+0x290`; `WipeoutMotion_Enter` 0x10c198 saves this into
    /// `prev_surface` `+0x310` and sets `+0x290 = 10`)
    pub surface: u8,
    /// `rider+0x310`: surface saved by `WipeoutMotion_Enter` 0x10c198 before setting `+0x290 = 10`
    pub prev_surface: u8,
    /// `rider+0x424`: current motion state (`Boarder_SetMotion` 0x11f610 -> `Boarder_EnterMotionState` 0x11c710:
    /// 1 air, 2 ground, 3 rail, 4 stationary/reset, 5 wipe-out, 6 wipe-out recovery)
    pub motion: u32,
    pub grind_time: f32,
    /// on a rail: the board's angle to the direction of travel, how far it has been turned in all,
    /// and how long it has been ridden sideways
    pub rail_twist: f32,
    pub rail_spun: f32,
    pub rail_side: f32,
    pub rail_entry: f32,
    pub rail_goal: f32,
    pub rail_held: bool,
    pub rail_side_signed: f32,
    /// seconds left of a shove, and which side it went to (+1 = right)
    pub shove: f32,
    pub shove_side: f32,
    /// the race around the rider as its control states read it (the pair records, the grudge; row G5h)
    pub seat: RaceSeat,
    /// over the line (`FinishState_Update` 0x106668): 0 braking, 1 coasting to a stop, 2 standing up
    /// and reacting; seconds since the line; whether it was a win (place < (N+1)/2)
    pub fin: Option<(u8, f32, bool)>,
    /// a show-off event: the course's pickups (multipliers, boost, time) only work in show-off
    pub showoff: bool,
    /// tricks landed since the trick book last looked (a human rider's only; fallback names when no `TRICKDEF.DAT`)
    pub landed: Vec<String>,
    /// `ScoreCall::TrickBook(id)` (`Score_TrickBookCheck` 0x1579e0, row C15b) queued for the app's career check
    pub trick_book_checks: Vec<[u32; 2]>,
    /// how the last wipe-out went (0 forwards, 1 backwards, 2 / 3 to a side) and how the last
    /// landing came down (0 clean, 1 / 2 crooked to a side, 3 tilted)
    pub crash_kind: u8,
    pub land_kind: u8,
    /// riding switch: the stance word rider+0x1b4 differs from the natural stance stats+0x40 (`data.goofy`); the
    /// word itself is [`Rider::stance`]
    pub switch: bool,
    pub score: u32,
    /// boost meter, 0..1
    pub boost: f32,
    pub boosting: bool,
    /// name and points of the last trick, and seconds left to show it
    pub last_trick: String,
    pub trick_timer: f32,
    /// seconds left recovering from a bad landing, and from a hard (but clean) one
    pub crashed: f32,
    pub hard_land: f32,
    /// analog crouch and brake (0..1), the crouch kept for a jump that is about to fire, and how
    /// long until it fires
    pub crouch_v: f32,
    pub brake_v: f32,
    pub jump_c: f32,
    pub jump_delay: f32,
    /// the board's height above the snow (m, along the normal) from the last probe
    pub height: f32,
    /// which way the course goes here (the rider pushes himself along only roughly that way)
    pub course_dir: Option<Vec3>,
    /// the race line near the rider and 8 m further along it (the original's 0x350 / 0x360): the
    /// tumble is pulled toward the first, and gets up facing the second
    pub course_pts: Option<(Vec3, Vec3)>,
    /// the wipe-out body (motion 5 / 6), and where and against what the crash happened (point,
    /// normal) for its first bounce
    pub wipe: Option<Wipe>,
    /// the sitting start's get-up motion (motion 6 in state 0x12, `GetUpMotion_Update` 0x1102c8): its record while it runs
    pub sit_getup: Option<Wipe>,
    pub crash_at: Option<(Vec3, Vec3)>,
    /// back up without a get-up clip (CT_CRUNCH2BASE / STRETCH2BASE, A_FALLRECOVER): the clip id
    /// and seconds into it, for the body
    pub recover: Option<(u16, f32)>,
    /// a computer rider (put back on its feet rather than reset)
    pub ai: bool,
    /// a wipe-out (motion 5/6): seconds down, seconds of it in contact with the snow, seconds into
    /// getting up (negative while still tumbling), and whether it lasted so long the rider is put back
    pub down_t: f32,
    pub getup: f32,
    /// the last wall knock this step: the body sphere's centre and the speed going in (m/s)
    pub wall_hit: Option<(Vec3, f32)>,
    /// speed-boost pickup (script op 0x11): seconds of full boost without the meter; spin-boost
    /// (op 0x12): seconds in which a takeoff spins and flips 1.6x as fast
    pub speed_timer: f32,
    pub spin_timer: f32,
    /// Megaplex tube: which way the rider came in (picks the way out), MAX when not in it
    pub tube_class: u8,
    /// rider+0x1c0, the body's offset along the rider's up (cm; `Boarder_UpdatePose` 0x129628 reads it in motions 2
    /// and 4). Written by the gate (`Boarder_PlaceAtStart` 0x11a840, `GateAnticipateControl_Update` 0x105f58 and
    /// `GateLaunchControl_Update` 0x1062b0 every tick: `gate::gate_body_offset`) and by the ground tick's bob
    /// (`GroundMotion_Update` 0x10a0d8, 0x10a5dc / 0x10a6ac); nothing else writes it, so it holds through the air.
    pub body_off: f32,
    /// the start gate's lean record (rider+0x238 now, +0x23c rate, +0x240 target): the gate clip's phase
    /// (`AnimMode_GateLeanFrame` 0x160af0) through the countdown (state 8) and the launch (9)
    pub gate_p: f32, pub gate_rate: f32, pub gate_target: f32,
    /// `cGateAnticipateControl`'s own fields (state+8 time held still, +0xc lowest, +0x10 highest lean)
    pub gate_rock_st: crate::gate::Rock,
    /// a computer rider's side it rocks to in the gate (the computer's +0x868, `aictl::controls_countdown`)
    pub gate_side: f32,
    /// the race's state as the game's controls read it (gApp+0x730 → +0x1c → +0x1c; 4 once racing): the host's to
    /// set, read by `SitAndWaitControl_Update` 0x105bc0
    pub race_state: i32,
    /// the ground spring band in use (eases toward the surface's)
    pub band: (f32, f32),
    /// a "Late" trick: the rotation already banked in this jump, and that the next part is late
    pub spin_base: f32,
    pub flip_base: f32,
    pub late: bool,
    pub spin_used: bool,
    /// what put the rider down last (for the headless checks)
    pub cause: &'static str,
    /// rotation in the air: spin and flip, and whether the stick has been let go
    pub spin_ax: Axis,
    pub flip_ax: Axis,
    pub air_mode2: bool,
    /// on a rail: sideways offset from it (m) and seconds on it
    pub rail_off: f32,
    pub rail_time: f32,
    pub rail_halves: u32,
    pub boost_was: bool,
    /// tricks landed in a row (and rails over a second): two or more pay a chain bonus
    pub chain: u32,
    // ---- uber tricks
    /// this rider's signature moves: (clip name, length in frames at 30 a second)
    pub ubers: Vec<(String, f32)>,
    /// frames into the current uber trick (0 = not doing one) and which one
    pub uber: f32,
    pub uber_id: usize,
    uber_scored: bool,
    /// uber tricks landed this run; six spell TRICKY and make boost unlimited
    pub letters: u8,
    /// from a multiplier pickup: applied to the next trick landed
    pub multiplier: u32,
    /// the score object (rider+0x5820): every trick, rail, grab, crash and bank goes through the game's own
    /// functions in `score.rs` (checked bit for bit); `score` and `letters` are read from it
    pub sc: Score,
    /// time not yet run through the 60 Hz score tick and meter drain (`Score_Tick`, `Boarder_DrainMeter`)
    pub tick_acc: f32,
    /// rider+0x28: full meters, mod 4 (`Boarder_AddMeter`)
    pub full_count: i32,
    /// rider+0x1dc on a rail: how the board sits on it (1 along, 2 backward, 3 and 4 across), from the capture
    pub rail_kind: u32,
    /// the rail motion object's +8: the lean angle (rad) that tips the normal on a steep rail, zero at the capture
    /// (`RailSlideMotion_Enter` 0x10b068), moved on by `ground_tick::rail_lean_angle` every tick on the rail
    pub rail_lean: f32,
    /// the rail quarter turns committed so far (`RailSlideControl_CommitQuarterTurn`), from the entry angle
    pub rail_goal0: f32,
    pub rail_committed: f32,
    /// the parts of the trick being shown, joined when its points come in
    pub show_parts: Vec<String>,
    /// what the rider asked of the audio object (`DAT_00343050`) since the app last took it, in order
    pub speech: Vec<RiderSpeech>,
    /// the race index ([`Rider::slot`]) of the rider whose hit [`Rider::hit`] takes next (u32::MAX: none known)
    pub hit_by: u32,
    /// this grab started scoring (`Score_StartGrab`) and was tweaked (its rate and its name the tweak's)
    pub grab_scored: bool,
    pub grab_tw: bool,
    /// the game-side rider of the exact ground tick (`ground_tick.rs`), kept between ticks
    pub gm: Option<ground_tick::GroundCache>,
    /// the crash on surface 6 or 10 sprays from here: (position, velocity, normal), for the effects (row G19)
    pub crash_spray: Option<(Vec3, Vec3, Vec3)>,
    /// normal impact speed (cm/s, negative into the snow) of a clean landing, for `Fx_SpawnLandingPuffs` 0x12e0e8
    pub land_puffs_vn: Option<f32>,
    /// the lean record (board row G20b): rider+0x244 the value (the probe's sideways offset, with `stats.scale`),
    /// +0x248 the rate and +0x24c the target, eased by `lean_ease` and aimed by `lean_aim` (`ground_tick.rs`)
    pub lean: [f32; 3],
    /// the rider's up, rider+0x2c0 (board row G20c), in the game's space (z up, w 0): the normal at `Boarder_PlaceAt`
    /// 0x11cae8, then unit(up + 0.5 · normal) at the end of every tick (`lean_up`, `Boarder_UpdateLeanTargets`
    /// 0x129500); the ground tick's springs and bob read it, `Boarder_UpdatePose` 0x129628 draws along it
    pub up: [f32; 4],
    /// rider+0x308: how high the body is drawn above the snow, cm (board row G16; `pose::ease_body_height`): the
    /// model is drawn at the position + this along the rider's up (`Boarder_UpdatePose` 0x129628)
    pub body_height: f32,
    /// the board's attitude the game keeps through the air (board rows G20c3b, G20c3c): the quaternion rider+0x170 and
    /// the axes +0x180..+0x1b0, and the port's yaw they were made for. Set at a placement (`Boarder_PlaceAt` 0x11cae8,
    /// `orient::placed_attitude`) and at a take-off off the snow (what the ground tick that took off left:
    /// `GroundCache::attitude`). The game's quaternion is not turned by the trick's spin and flip (those are the
    /// separate angles rider+0x1d0 and +0x1d4, applied at the pose, `pose::board_frame`), so it stays as it was until
    /// the landing; `seed_ground` starts the ground tick from it while the port left the yaw alone, spin and flip at
    /// zero. Dropped by the first ground tick (the game-side rider's own quaternion takes over) and by any spin or
    /// flip in the air (their landing alignment is `SpinState_Update`, rows G20c3c2 and G1a5b3b); only the wall bump
    /// of `AirMotion_Update` 0x108378 turns it besides, on the course (row G20c3c3, `Rider::air_wall`).
    pub att: Option<(Orient, f32)>,
    /// the last patch the ground probe hit (rider+0x430), for `World_RayCast` on the course (row E7c3)
    pub last_hit: crate::terrain::LastHit,
    /// +0x2e4: the walls' impacts (`Boarder_AccumulateImpact` 0x125c48), decaying each tick ([`Rider::impact_tick`])
    pub impact: f32,
    /// +0x2f0: the last impact's normal, shrinking each tick
    pub impact_n: [f32; 4],
    /// +0x300: the air's wall knocks (`Boarder_WallImpactCheck` 0x1265c8 in motion 1), decaying each tick
    pub knocks: f32,
    /// +0x460: the rider's index in the race (0 the player, the computer riders after it)
    pub slot: u32,
    /// a placement's ray still to cast (`Boarder_PlaceAt`: the place, the game's heading): the respawn has no world,
    /// so the rider's next step casts it
    pub place_ray: Option<(Vec3, f32)>,
    /// the last placement was a start's (`cBoarder::vf8` 0x116ab8: height 0, no speed, motion 4): on the placement's
    /// ray the rider stands on the hit, on the ground ([`Rider::place_start`])
    pub place_start: bool,
    /// +0x2e0: the kind of the ground probe's last hit (0 terrain, 1 an object with no surface, 2 a moving one), kept
    /// from the landing's probe into the ground tick and back
    pub hit_kind: u32,
    /// +0x57f4: the flight's landing time `AirPredict_AtTakeoff` 0x123b10 predicts at a take-off from the snow (0
    /// with no landing found), and the take-offs it was made for (row G10b2c2c2: what `Sfx_OnAirEnter` reads)
    pub land_time: f32,
    pub takeoffs: u32,
    /// +0x284: the rail's fall-off blend, as the last rail tick left it (read by `Rail_TryCapture`)
    pub rail_blend: f32,
    /// +0x290: the rail's word the capture found (its owner's +0x24)
    pub rail_word: u32,
    /// on a rail of the course's grid (caught by the game's capture): the rail tick is `RailSlideMotion_Update`
    /// (row G20c2c3), and +0x2d0 the last rail point it found
    pub rail_grid: bool,
    pub rail_hit: [f32; 4],
    /// the spin state on the game's code (row G1a5b3b1): `SpinState_Update`'s object while the rider is in the air
    /// after a take-off (state 0x10), and the pad the game reads (the device the mapper reads, its button map)
    pub spin_st: Option<crate::spin::SpinObj>,
    pub pad_dev: crate::controls::PadDevice,
    /// when true, `pad_dev` was populated by the host's `Ps2Pad::play` (`inputring`, row E10c3) and `read_pad` must
    /// not overwrite it from the port's `Input`
    pub pad_from_host: bool,
    /// parsed `DATA/CONFIG/BTNMAP<n>.DAT` (`Pad_ParseButtonMap` 0x179b18, row E10c3); when `Some`, `button_map()`
    /// binds it via `input::bind` (`Pad_SetupVibration` 0x152770) instead of `ButtonMap::btnmap`
    pub pad_cfg: Option<crate::input::PadConfig>,
    /// optional `Pad_SetConfig` 0x17a2f8 table override (`input::LessonPads::swap`, row C11e: preview uses default map 0)
    pub pad_tables: Option<crate::input::PadTables>,
    /// the vibration object `Pad_SetupVibration` 0x152770 allocates at `cPlayer +0x874` (`Vibration_Construct`
    /// 0x150a70, `Rumble_Add` 0x150be8, `Rumble_Impact` 0x150a80, `Rumble_Update` 0x150d18)
    pub vibration: crate::control::Rumble,
    /// `cPS2Device` motor state (`vf3` 0x17b590 small, `vf4` 0x17b5b0 large, `vf5` 0x17b5e8 allow, `vf9` 0x17b270 tick)
    pub pad_rumble: crate::input::Rumble,
    /// true when a menu/replay mode holds off pad motors (`impact::muted`, `RumbleEnv::held_off`)
    pub rumble_muted: bool,
    /// the take-off's flight prediction (`cAirPredict`, rider+0x57b0): ticked by `AirPredict_Tick` 0x123ec8 in
    /// `AirMotion_Update` 0x108378 and cleared by `AirPredict_ClearLandTime` 0x123f00 on landing (row E8r)
    pub predict: crate::air::Predict,
    /// the take-off's flight prediction: landing point, velocity, normal and surface word (+0x57c0..+0x57f0)
    pub land_point: [f32; 4],
    pub land_vel: [f32; 4],
    pub land_word: u32,
    pub land_normal: [f32; 4],
    /// `rider+0x29c` surface ticks in air, `rider+0x798` landing normal impact speed (negated), `rider+0x28`
    /// celebration counter (0..3), and `rider+0x330` board side on surface
    pub air_surface_ticks: i32,
    pub land_fall: f32,
    pub celebrate_idx: i32,
    /// rider+0x2c and +0x30: the tick a celebration / a disappointment started (−1: none), +0x34 the celebration's
    /// amount (`Boarder_StartCelebrate` 0x11f3b8, `Boarder_StartDisappointed` 0x11f3f8; played by `Boarder_PlayCelebrate`
    /// 0x128150 and `Boarder_PlayDisappointed` 0x127e80 within 360 ticks)
    pub celebrate: i32,
    pub celebrate_amt: f32,
    pub disappointed: i32,
    /// stats+0x74: the player's level (`Career_GetPlayerLevel` 0x164840 at 0x16ab20 in `Career_SetupPlayerRider` 0x16a9d8; 0 for a
    /// computer rider, `Career_SetupAIRider`); the app hands the career's in for the player
    pub level: u32,
    pub air_side: [f32; 4],
    /// the wind-ups the last take-off left the snow with (rider+0x220, +0x22c, before `Takeoff_SetSpinRates` clears them)
    pub takeoff_wind: (f32, f32),
    /// ticks before this rider can be hit by another again (`Boarder_RiderCollisions`: three ticks)
    pub hit_wait: u8,
    /// the control state (rider+0x428, rows G1i1, G1i2a, G1i2b: [`control_tick`]), the cruise / landing / natural-air
    /// / rail state objects, the prewind flag (+8), the hosted trick-clip state (`SpinState_UpdateTrickClips` 0x1272e8),
    /// the records the states set and the boost level they left (+0x130)
    pub ctl: u32,
    pub cruise: crate::control::Cruise,
    /// the bump state's object (`cBumpControl`, rider's handler +0x610: +8 the stumble's turn, +0xc how much of it
    /// is done)
    pub bump: crate::control::Bump,
    pub land_normal_ctl: crate::control::LandNormal,
    pub natural_air_ctl: crate::control::NaturalAir,
    pub rail_ctl: crate::rail_control::RailControl,
    rail_turn_t: f32,
    pub prewind_started: u32,
    pub trick_ctl: control_tick::TrickClips,
    pub rec: control_tick::Records,
    pub boost_lvl: f32,
    /// +0x304, the reset flag: 1 for a reset the game asks itself, 0 for the reset button; `Boarder_PlaceAt`
    /// 0x11cae8 charges the meter when it is 0, and clears it
    pub reset_flag: u32,
    /// a reset a control state asked for this tick (`Boarder_RequestReset` 0x118f10), with its store of +0x304
    reset_req: Option<Option<u32>>,
    /// the reset state (rider state 0x16 in motion 4, row E1b2g7d3b4h): `ResetState_Update` 0x106a90 ticks it while
    /// the rider stands still, then places it ([`Rider::safe`], which the host keeps where the game would place it)
    pub reset: Option<crate::reset::ResetState>,
    /// the game ticks owed to the reset state (it moves on 1/60 a tick)
    reset_acc: f32,
    /// +0x448 the rider's fade (1 drawn whole) and +0x44c the screen's (`cBlackFadeOverlay::Draw` 0x1af320)
    pub fade: (f32, f32),
    /// what `Boarder_RequestReset` 0x118f10 reads of the race, kept by the host
    pub reset_ctx: ResetCtx,
    /// `cBoarder::vf7` 0x117198's boarder fields not kept elsewhere on `Rider` (row G1i2c: weather +0x18, distance
    /// +0x164, pitch +0x168, remaining ease records, quadrant blend +0x274..+0x280, +0x30c, events +0x384/+0x388)
    pub vf7: crate::boarder_tick::TickRider,
    /// `Boarder_AddSpeedSample` 0x155dc8 (`score+0xdc` sum, `score+0xe0` count)
    pub speed_sum: f32,
    pub speed_samples: f32,
    /// Live `AnimCtl` + `PoseBlend` host handle (`rider+0x46c0`, rows G5d1–G5d2); `None` when running without disc `.afl`s
    pub anim: Option<crate::animhost::RiderAnim>,
    /// Clip length & marker table read from `.afl` headers (`AnimClip_Advance` 0x15a030, row E8t)
    pub clip_markers: Option<std::sync::Arc<tricky_data::afl::ClipMarkerBank>>,
    /// Per-rider tick counter for `Boarder_PickIdleClip` 0x11d4e8 (`tick % 18 == 0`)
    pub anim_tick: i32,
}

/// The race as `Boarder_RequestReset` 0x118f10 reads it for a rider: `AIP_CanResetAt` 0x196858 on its path at its
/// place there (`no_reset` its negation), the game mode (0x32de8c) and course (0x32de88), and every rider of the race
/// in race order (`me` this one) with its distance to the finish, place and velocity (cm, cm/s)
#[derive(Clone, Debug, Default)]
pub struct ResetCtx {
    pub no_reset: bool,
    pub mode: i32,
    pub course: i32,
    pub me: usize,
    pub riders: Vec<crate::reset::RaceRider>,
}

pub fn heading(yaw: f32) -> Vec3 { Vec3::new(-yaw.sin(), 0.0, -yaw.cos()) }

/// The first argument `Boarder_PlaceAt` 0x11cae8 gets for a port yaw (board row G20c3b): the angle of the board's
/// forward from +x in the game's space (x, y flat, z up), which is `atan2(dir.y, dir.x)` of the direction the callers
/// read from the path (`ResetState_PlaceRider` 0x119220, the start line in `cBoarder::vf8` 0x116ab8; both with the
/// inline atan2 of `Boarder_UpdateOrientation` 0x129008, so in (−π, π]). The port's forward `heading(yaw)` is
/// (−sin, 0, −cos) in x, y up, z toward the viewer; as the game's (x, −z, y) it points at atan2(cos yaw, −sin yaw)
/// = yaw + π/2, wrapped.
pub fn placed_heading(yaw: f32) -> f32 { wrap(yaw + std::f32::consts::FRAC_PI_2) }

impl Rider {
    pub fn new(pos: Vec3, yaw: f32) -> Self {
        let mut r = Self { pos, vel: Vec3::ZERO, yaw, grounded: false, normal: Vec3::Y, charge: 0.0, air_time: 0.0,
               spawn: (pos, yaw), safe: (pos, yaw), safe_timer: 0.0, safe_external: false, safe_heading: None, respawns: 0, rail: None, rail_cooldown: 0.0, input: Input::default(),
               spin: 0.0, flip: 0.0, flip_dir: 0.0, wind: 0.0, wind_flip: 0.0, cap: SPEED_CAP, steer: 0.0, grab: 0, grab_hold: 0.0, grab_out: None, grab_done: [false; 16], grab_tweaked: [false; 16], ubers_done: 0, switch_takeoff: false, from_rail: false, uber_timer: 0.0, stats: Stats::default(), data: &RIDERS[0], surface: 1, prev_surface: 1, motion: 1, grind_time: 0.0, rail_twist: 0.0, rail_spun: 0.0, rail_side: 0.0, rail_entry: 0.0, rail_goal: 0.0, rail_held: false, rail_side_signed: 0.0, shove: 0.0, shove_side: 1.0, seat: RaceSeat::default(), fin: None, showoff: false, landed: Vec::new(), trick_book_checks: Vec::new(), crash_kind: 0, land_kind: 0, switch: false, score: 0, boost: 0.0, boosting: false, body_height: 0.0,
               last_trick: String::new(), trick_timer: 0.0, crashed: 0.0, hard_land: 0.0, crouch_v: 0.0, brake_v: 0.0, jump_c: 0.0, jump_delay: 0.0, height: 0.0,
               course_dir: None, course_pts: None, wipe: None, sit_getup: None, crash_at: None, gm: None, crash_spray: None, land_puffs_vn: None, lean: [0.0; 3], up: [0.0, 0.0, 1.0, 0.0], recover: None, ai: false, down_t: 0.0, getup: -1.0, wall_hit: None, speed_timer: 0.0, spin_timer: 0.0, spin_used: false, tube_class: u8::MAX, body_off: 0.0, gate_p: 0.0, gate_rate: 0.0, gate_target: 0.0, gate_rock_st: crate::gate::Rock { still: 0.0, low: 0.0, high: 0.0 }, gate_side: 0.0, race_state: 0, band: (0.005, 0.0250417), spin_base: 0.0, flip_base: 0.0, late: false, cause: "", spin_ax: Axis::default(), flip_ax: Axis::default(), air_mode2: false, rail_off: 0.0, rail_time: 0.0, rail_halves: 0, boost_was: false, chain: 0,
               ubers: Vec::new(), uber: 0.0, uber_id: 0, uber_scored: false, letters: 0, multiplier: 1,
               sc: new_score(), tick_acc: 0.0, full_count: 0, rail_kind: 0, rail_lean: 0.0, rail_goal0: 0.0, rail_committed: 0.0, show_parts: Vec::new(), speech: Vec::new(), hit_by: u32::MAX, grab_scored: false, grab_tw: false, hit_wait: 0, att: None, last_hit: Default::default(), impact: 0.0, impact_n: [0.0; 4], knocks: 0.0, slot: 0, place_ray: None, place_start: false, hit_kind: 0, land_time: 0.0, takeoffs: 0, rail_blend: 0.0, rail_word: 0, rail_grid: false, rail_hit: [0.0; 4], spin_st: None, pad_dev: Default::default(), pad_from_host: false, pad_cfg: None, pad_tables: None, vibration: Default::default(), pad_rumble: Default::default(), rumble_muted: false, land_point: [0.0; 4], land_vel: [0.0; 4], land_word: u32::MAX, land_normal: [0.0, 0.0, 1.0, 0.0], takeoff_wind: (0.0, 0.0), ctl: control_tick::CRUISE, cruise: Default::default(), bump: Default::default(), land_normal_ctl: Default::default(), natural_air_ctl: Default::default(), rail_ctl: Default::default(), rail_turn_t: 0.0, prewind_started: 0, trick_ctl: Default::default(), rec: Default::default(), boost_lvl: 0.0, reset_flag: 0, reset_req: None, reset: None, reset_acc: 0.0, fade: (1.0, 0.0), reset_ctx: ResetCtx::default(),
               vf7: crate::boarder_tick::TickRider { active: 1, time_scale: 1.0, speed_limit: SPEED_CAP * 100.0, ..Default::default() }, speed_sum: 0.0, speed_samples: 0.0, anim: None, clip_markers: None, anim_tick: 0,
               predict: crate::air::Predict { word: u32::MAX, normal: [0.0, 0.0, 1.0, 0.0], ..Default::default() },
               air_surface_ticks: 0, land_fall: 0.0, celebrate_idx: 0, celebrate: -1, celebrate_amt: 0.0, disappointed: -1, level: 0, air_side: [0.0; 4] };
        // the start line's `Boarder_PlaceAt` 0x11cae8 (`cBoarder::vf8` 0x116ab8: heading from the path's direction)
        r.att = Some((orient::placed_attitude(placed_heading(yaw), None), yaw));
        r
    }

    /// Attach a [`tricky_data::afl::ClipMarkerBank`] loaded from `.afl` headers (row E8t) for grab/tweak/uber
    /// marker gates when running without a live [`crate::animhost::AnimHost`].
    pub fn attach_clip_markers(&mut self, bank: std::sync::Arc<tricky_data::afl::ClipMarkerBank>) {
        self.clip_markers = Some(bank);
    }

    /// Look up `.afl` clip length & markers (`+0xc..+0x14`, `0xffff` = unused) by clip name.
    pub fn clip_markers_by_name(&self, name: &str) -> Option<tricky_data::afl::ClipMarkers> {
        self.clip_markers.as_ref()?.get(name)
    }

    /// Look up `.afl` clip length & markers for a game clip id (`0x278..=0x2db`: grabs `0xe`, tweaks `0xf`, ubers `0x10`)
    /// using `AnimClip_ResolveAnmIndex` 0x15ada8 (`crate::animids::resolve_clip_name`) against the attached
    /// `.afl` [`tricky_data::afl::ClipMarkerBank`].
    pub fn clip_markers_for(&self, clip: u32) -> tricky_data::afl::ClipMarkers {
        let ch = RIDERS.iter().position(|r| r.name == self.data.name).unwrap_or(0) as u32;
        if let Some(name) = crate::animids::resolve_clip_name(clip, self.stats.kind as u32, ch) {
            if let Some(m) = self.clip_markers_by_name(name) {
                return m;
            }
        }
        // STANDIN: fallback clip markers only when no `.afl` files were loaded from disc
        if (0x2ac..=0x2db).contains(&clip) {
            let len = self.ubers.get(self.uber_id).map_or(60.0, |u| u.1).round().clamp(4.0, 600.0) as u16;
            let m3 = len.saturating_sub(10).max(1);
            tricky_data::afl::ClipMarkers { frames: len, markers: [10, tricky_data::afl::MARKER_UNUSED, m3, m3] }
        } else {
            tricky_data::afl::ClipMarkers { frames: 33, markers: [10, 17, 25, 25] }
        }
    }

    /// `.afl` clip markers for a grab/tweak row `0..15` of the rider's current character and board class.
    fn grab_row_markers(&self, row: usize, tweak: bool) -> tricky_data::afl::ClipMarkers {
        let ch = RIDERS.iter().position(|r| r.name == self.data.name).unwrap_or(0);
        let board = (self.stats.kind as usize).min(2);
        let r = tricky_data::trick_slots::TRICK_SLOTS[ch][board][row.min(14)];
        let clip = if tweak { r[2] } else { r[1] } as u32;
        self.clip_markers_for(clip)
    }

    /// `.afl` clip markers for the active legacy `self.uber` / `self.uber_id` slot.
    fn active_uber_markers(&self) -> tricky_data::afl::ClipMarkers {
        if let Some((name, len)) = self.ubers.get(self.uber_id) {
            if let Some(m) = self.clip_markers_by_name(name) {
                return m;
            }
            let len = len.round().clamp(4.0, 600.0) as u16;
            let m3 = len.saturating_sub(10).max(1);
            return tricky_data::afl::ClipMarkers { frames: len, markers: [10, tricky_data::afl::MARKER_UNUSED, m3, m3] };
        }
        let ch = RIDERS.iter().position(|r| r.name == self.data.name).unwrap_or(0);
        let board = (self.stats.kind as usize).min(2);
        let uber = tricky_data::trick_slots::TRICK_SLOTS[ch][board][0][3] as u32;
        self.clip_markers_for(uber)
    }

    /// Attach a live [`crate::animhost::RiderAnim`] (`AnimCtl` + `PoseBlend`, row G5d2), syncing stats & stance and
    /// starting layer 0 on the appropriate base clip (`0x1ff` on snow, `0x223` in air).
    pub fn attach_anim(&mut self, anim: crate::animhost::RiderAnim) {
        let ch = RIDERS.iter().position(|r| r.name == self.data.name).unwrap_or(0) as u32;
        anim.set_stats(ch, self.stats.kind as u32, self.stats.scale, self.stats.bytes);
        anim.reset();
        anim.reset_trick_clips();
        // the stance and its facing as `Boarder_PlaceAt` 0x11cae8 (0x11ce14..0x11ce9c) leaves them
        anim.set_stance(self.stance());
        anim.set_facing(crate::gate::stance_facing(self.stance()));
        let init_clip = if self.grounded { 0x1ff } else { 0x223 };
        anim.play_clip(init_clip, 0, 5, &mut crate::rand::rand_game);
        anim.sync_rider(&self.anim_inputs());
        anim.update_layers(0.0, &mut crate::rand::rand_game);
        let pin = self.pose_update_in();
        anim.update_pose(&pin);
        self.anim = Some(anim);
    }

    /// Build [`crate::animhost::PoseUpdateIn`] from the rider's current physics & orientation state.
    pub(crate) fn pose_update_in(&self) -> crate::animhost::PoseUpdateIn {
        // the attitude rider+0x170 the pose starts from: on the snow the game's own ground tick keeps it on the
        // slope (`GroundMotion_Update` 0x10a0d8, the game-side rider in `gm`), the port's `att` otherwise
        let o = self.game_attitude();
        let motion = if self.reset.is_some() || self.ctl == control_tick::SCRIPTED || self.in_gate() {
            4
        } else if self.crashed > 0.0 {
            if self.motion == 6 { 6 } else { 5 }
        } else if self.rail.is_some() {
            3
        } else if self.grounded {
            2
        } else {
            1
        };
        crate::animhost::PoseUpdateIn {
            quat: o.q,
            // rider+0x214 in the game's sign (the port's steer is the other way: `port_from_records`)
            steer: -self.steer,
            motion,
            state: self.ctl,
            class: self.stats.kind as u32,
            natural_stance: self.data.goofy as u32,
            pos: ground_tick::to_game(self.pos, 100.0, 1.0),
            up: self.up,
            normal: ground_tick::game_dir(self.normal),
            height: self.body_height,
            side: self.wipe.as_ref().map_or(o.side, |w| w.probe_side()),
            lean: self.lean[0],
            scale: self.stats.scale,
            spin: self.spin,
            flip: self.flip,
            // rider+0x1c0: the gate's body offset, or the ground tick's bob since
            x1c0: self.body_off,
            x1cc: 0.0,
        }
    }

    /// Build the `AnimMode_*` (4..11) rider inputs from the rider's current state.
    pub(crate) fn anim_inputs(&self) -> crate::animhost::AnimRiderInputs {
        crate::animhost::AnimRiderInputs {
            switch: self.stance() != 0,
            row: if self.rail.is_some() { self.rail_kind } else { 0 },
            x1f0: self.vf7.eases[0][0],
            brake: self.rec.brake[0],
            crouch: self.rec.crouch[0],
            steer: self.rec.steer[0],
            spin_windup: self.rec.spin[0],
            flip_windup: self.rec.flip[0],
            gate_lean: self.gate_p,
            side: self.vf7.eases[4][0],
            dir_x: self.vf7.x27c,
            dir_y: self.vf7.x280,
            board_class: self.stats.kind as u32,
        }
    }
    /// `Boarder_Respawn`: dropped a metre above the snow, already moving down the course at 30 km/h.
    pub fn respawn(&mut self, at: (Vec3, f32)) {
        self.place(at.0, at.1, placed_heading(at.1));
    }
    /// The start's placement, `cBoarder::vf8` 0x116ab8 (0x116d5c..0x116db8): `Boarder_PlaceAt` 0x11cae8 at the start
    /// path's place and heading (`aiglue::gate_place`) with height 0 and a zero velocity, then `Boarder_SetMotion`(4)
    /// and `Boarder_SetState`(1). The rider stands where it is put: on the placement's ray (the next step) it is on the
    /// hit, grounded, and no motion runs until the start's states push it off (motion 2).
    pub fn place_start(&mut self, at: (Vec3, f32)) {
        self.respawn(at);
        self.place_start = true;
        self.pos = at.0;
        self.vel = Vec3::ZERO;
        self.set_motion(4);
        self.set_control(control_tick::SCRIPTED);
    }
    /// `Boarder_RequestReset` 0x118f10 from one of its callers, after the caller's store of +0x304 (`flag`; None for
    /// those that store none: `SpinState_Update` 0x100908, `NaturalAirControl_Update`, `RailSlideControl_Update`).
    /// Its callers that store: the controls on the reset button or off the course (`(pad ^ 1) & 1`: 0 for the
    /// button), `cBoarder::vf7` 0x117198's decays and floor (1), the trigger scripts' op 13 (1).
    pub fn request_reset(&mut self, flag: Option<u32>) {
        if let Some(f) = flag {
            self.reset_flag = f;
        }
        // (no control state runs in the reset state, so none asks again)
        if self.reset.is_some() {
            return;
        }
        let c = &self.reset_ctx;
        let me = c.riders.get(c.me).copied().unwrap_or_default();
        let q = crate::reset::Request {
            finish: if self.fin.is_some() { 0 } else { -1 },
            can_reset: !c.no_reset,
            x41c: !self.ai as i32,
            to_finish: me.to_finish,
            place: me.place,
            // the stats' byte +0x65, the profile's player number: −1 for a computer rider (`Career_GetPlayerLevel`)
            no_speed: self.ai,
            mode: c.mode,
            course: c.course,
            riders: &c.riders,
        };
        let Some(started) = crate::reset::request_reset(crate::reset::GATE_RESET_HEIGHT, &q) else { return };
        // `Boarder_RequestReset` 0x118f10 → `Sfx_OnRiderReset` 0x218eb0 (a local player's, +0x41c == 1) →
        // `Speech_OnRiderReset` 0x233a18
        if started.sound {
            self.speech.push(RiderSpeech::Reset);
        }
        self.reset = Some(started.state);
        self.reset_acc = 0.0;
        self.set_motion(4);
        self.set_control(control_tick::RESET);
    }

    /// Apply any pending `TriggerScript_ExecOp` 0x13bfd0 op 13 (`0x13c3b4`: `+0x304 = 1`, `Boarder_RequestReset`
    /// 0x118f10) emitted for this rider by a live `.ssf` script thread (synchronous contact or delayed `op 4` wait,
    /// row E1b2g7d3b4h2b).
    pub fn apply_script_reset(&mut self, world: &CollisionWorld) {
        if world.take_rider_reset(ground_tick::rider_id(self)) {
            self.request_reset(Some(1));
        }
    }

    /// `Boarder_SetMotion` 0x11f610 -> `Boarder_ExitMotionState` 0x11c6b0 / `Boarder_EnterMotionState` 0x11c710:
    /// updates `rider+0x424` (`self.motion`) and applies `WipeoutMotion_Enter` 0x10c198's surface write
    /// (`rider+0x310 = rider+0x290; rider+0x290 = 10`) when entering motion 5.
    pub fn set_motion(&mut self, new: u32) {
        for ch in crate::states::set_motion(&mut self.motion, new) {
            if let crate::states::Change::Enter(s, _) = ch {
                if s.addr == 0x10c198 {
                    self.prev_surface = self.surface;
                    self.surface = 10;
                }
            }
        }
    }
    /// `ResetState_Update` 0x106a90 for the ticks `dt` holds, the rider standing still (motion 4 does nothing); on its
    /// placing `ResetWaitControl_Exit` 0x106a48 (the fades back, +0x448 1 and +0x44c 0) and the rider placed at its
    /// safe spot (`Boarder_AdvanceOnPath` 0x118c08 and `ResetState_PlaceRider` 0x119220 are the host's, which keeps
    /// [`Rider::safe`] there while the reset runs). Its HUD item 0xc (the black fade) is the host's to show from
    /// [`Rider::fade`]
    pub fn reset_tick(&mut self, dt: f32) {
        self.reset_acc += dt * 60.0;
        while self.reset_acc > 0.5 {
            self.reset_acc -= 1.0;
            let Some(mut s) = self.reset else { return };
            let t = crate::reset::Tick { cam: if self.ai { -1 } else { 0 }, index: self.slot as i32, ..Default::default() };
            let (fade, calls) = crate::reset::reset_update(&mut s, &t, self.fade);
            self.fade = fade;
            self.reset = Some(s);
            if calls.iter().any(|c| matches!(c, crate::reset::TickCall::Place { .. })) {
                // (`Boarder_PlaceAt` 0x11cae8 at the state's height, 101.46 cm from every caller: `place`'s drop)
                self.reset = None;
                self.fade = (1.0, 0.0);
                match self.safe_heading {
                    Some(h) => self.respawn_heading(self.safe.0, h),
                    None => self.respawn(self.safe),
                }
                return;
            }
        }
    }
    /// `cBoarder::vf7` 0x117198's third reset (0x117c48..0x117c88): the rider's height (+0x148) under the world's
    /// floor (gWorld 0x346488 → +0xc: the `.ltg`'s box, its lowest z) less 10000 (100 m). STANDIN without the course's
    /// files (a levels folder): 30 m under the drawn mesh's lowest point
    pub fn below_world(&self, world: &CollisionWorld) -> bool {
        match &world.course {
            Some(c) => ground_tick::to_game(self.pos, 100.0, 1.0)[2] < c.floor - 10000.0,
            None => self.pos.y < world.min_y - 30.0,
        }
    }
    /// A respawn at the game's own heading (`Boarder_PlaceAt`'s f12, as its callers make it: the inline atan2 of a
    /// direction in the game's space, `jump::atan2_inline`), kept exact on the rider; the port's yaw follows from it
    pub fn respawn_heading(&mut self, pos: Vec3, heading: f32) {
        self.place(pos, wrap(heading - std::f32::consts::FRAC_PI_2), heading);
    }
    fn place(&mut self, pos: Vec3, yaw: f32, game_heading: f32) {
        let at = (pos, yaw);
        self.place_ray = Some((pos, game_heading));
        // `Boarder_PlaceAt` 0x11cae8 (0x11cb48, 0x11cb54): `Boarder_StartCelebrate` / `_StartDisappointed` with 0: none
        self.celebrate = -1;
        self.disappointed = -1;
        self.place_start = false;
        self.pos = at.0 + Vec3::Y * 1.0146;
        self.yaw = at.1;
        self.fin = None;
        self.vel = heading(at.1) * 8.3333;
        self.crashed = 0.0;
        self.getup = -1.0;
        self.wipe = None;
        self.sit_getup = None;
        self.recover = None;
        self.grounded = false;
        if let Some(a) = &self.anim {
            a.reset();
            a.reset_trick_clips();
            // `Boarder_PlaceAt` 0x11cae8 (0x11ce14..0x11ce9c): the stance rider+0x1b4 and the controller's +0x14 =
            // the natural stance stats+0x40, the facing its angle (π or 0, wrapped)
            let natural = self.data.goofy as u32;
            a.set_stance(natural);
            a.set_facing(crate::gate::stance_facing(natural));
            a.play_clip(0x1ff, 0, 5, &mut crate::rand::rand_game);
        }
        self.set_motion(1);
        self.set_control(control_tick::NATURAL_AIR);
        self.charge = 0.0;
        self.air_time = 0.0;
        self.rail = None;
        self.spin = 0.0;
        self.flip = 0.0;
        self.flip_dir = 0.0;
        self.switch = false;
        self.wind = 0.0;
        self.wind_flip = 0.0;
        self.cap = SPEED_CAP;
        self.clear_air();
        self.from_rail = false;
        self.grind_time = 0.0;
        // `Boarder_PlaceAt` 0x11cae8 zeroes the lean record (+0x244, +0x248, +0x24c)
        self.lean = [0.0; 3];
        // `Boarder_PlaceAt` 0x11cae8 sets the normal (+0x2a0) to the ray hit's under the spawn, (0,0,1,0) when it hits
        // nothing, and copies it to the rider's up (+0x2c0): flat here, and the hit's when the next step casts the ray
        // (`place_ray`; row G20c3b4)
        self.normal = ground_tick::port_dir(ground_tick::placed_normal(None));
        self.up = ground_tick::game_dir(self.normal);
        // and its attitude (G20c3b), which the game keeps through the drop: the quaternion is only turned by the
        // placement's ray (cast on the next step, `place_ray`), the heading and nothing else
        self.att = Some((orient::placed_attitude(game_heading, None), self.yaw));
        // `Boarder_PlaceAt` 0x11cae8 (0x11cf40..0x11cf6c): the chain banked (`Score_BankPoints` 0x155aa8); its
        // meter change (−0.12) applied only with the reset flag +0x304 clear (the reset button, a start), else the
        // flag cleared
        let (m, calls) = self.sc.bank_points();
        self.show(&calls);
        if self.reset_flag == 0 {
            self.add_meter(m);
        }
        self.reset_flag = 0;
        self.respawns += 1;
        // `Boarder_PlaceAt` 0x11cae8 updates the posed skeleton & `CollBody` at the new spawn so the first
        // post-respawn `AirMotion_Update` / `WipeoutMotion_Enter` never reads the stale pre-respawn `CollBody`.
        if let Some(a) = self.anim.clone() {
            let inp = self.anim_inputs();
            a.sync_rider(&inp);
            a.update_layers(0.0, &mut crate::rand::rand_game);
            let pin = self.pose_update_in();
            a.update_pose(&pin);
        }
    }
    pub fn clear_air(&mut self) {
        self.end_spin();
        self.trick_ctl.reset();
        self.spin = 0.0;
        self.flip = 0.0;
        self.spin_base = 0.0;
        self.flip_base = 0.0;
        self.late = false;
        self.flip_dir = 0.0;
        self.grab = 0;
        self.grab_hold = 0.0;
        self.grab_out = None;
        self.grab_done = [false; 16];
        self.grab_tweaked = [false; 16];
        self.ubers_done = 0;
        self.uber = 0.0;
        self.uber_scored = false;
    }
    /// The boost meter (`Boarder_AddMeter` 0x11b018, exact): the gain scaled by the meter stat, clamped to 0..1; a
    /// gain at a full meter (re)opens the twenty-second uber window.
    pub fn add_meter(&mut self, units: f32) {
        let mut f = crate::boarder::Fields { meter: self.boost, uber_timer: self.uber_timer, full_count: self.full_count, ..Default::default() };
        let (_, calls) = crate::boarder::add_meter(units, self.stats.bytes[crate::stats::METER], &mut f);
        // `Audio_TrickyTrigger` 0x21c610 (the rider)
        if calls.contains(&crate::boarder::Call::Tricky) {
            self.speech.push(RiderSpeech::Tricky { finished: self.fin.is_some(), ubers: self.sc.x88 });
        }
        self.boost = f.meter;
        self.uber_timer = f.uber_timer;
        self.full_count = f.full_count;
    }
    /// The game's per-tick score step (`Score_Tick` 0x156e80, called from `cBoarder::vf7` 0x117198) and meter drain
    /// (`Boarder_DrainMeter` 0x11b1f8, called per rider in the race tick 0x113870), at 60 Hz whatever the physics step.
    fn score_ticks(&mut self, dt: f32, drain: bool) {
        // rider+0x418: −1 until the line, then the finish time (`Boarder_Finish` 0x11da40: race time × 100);
        // only its sign is read here (STANDIN: the time itself is not kept)
        self.sc.rider_418 = if self.fin.is_some() { 0 } else { -1 };
        self.tick_acc += dt;
        while self.tick_acc >= 1.0 / 60.0 {
            self.tick_acc -= 1.0 / 60.0;
            self.hit_wait = self.hit_wait.saturating_sub(1);
            let speed = match self.rail { Some((_, _, s)) => s.abs(), None => self.vel.length() } * 100.0;
            self.sc.tick(speed);
            if drain {
                let mut f = crate::boarder::Fields { meter: self.boost, uber_timer: self.uber_timer, full_count: self.full_count, ..Default::default() };
                crate::boarder::drain_meter(self.motion == 1, self.fin.is_none(), self.stats.bytes[crate::stats::LEAK], self.tricky(), &mut f);
                self.boost = f.meter;
                self.uber_timer = f.uber_timer;
            }
        }
        self.sync_score();
    }
    fn sync_score(&mut self) {
        self.score = self.sc.xf0;
        self.letters = self.sc.x88.clamp(0, 6) as u8;
    }
    /// What the score functions said, for the HUD: the trick's name (`Score_FormatTrickName` on the id the
    /// announcer gets), its bonuses, and its points when they come in.
    fn show(&mut self, calls: &[ScoreCall]) {
        for c in calls {
            // `Scoring_PushMessage` 0x157330: every message into the score's timed entries
            if let ScoreCall::Message(life, kind, value, extra) = *c {
                self.sc.push_message(life, kind, value, extra);
            }
            // `Score_AnnounceTrick` 0x157088: for the focus player (`Score_IsFocusPlayer` 0x157c50: the lead or focus
            // rider not over the line) the announcer, then the id kept and its message
            if let ScoreCall::Announce(id, repeat) = *c {
                if !self.ai && self.fin.is_none() {
                    let points = crate::score::calc_points(self.sc.units, self.sc.mult);
                    self.speech.push(RiderSpeech::Trick { id, repeat, points });
                }
                if let ScoreCall::Message(life, kind, value, extra) = self.sc.announce_trick(id, repeat) {
                    self.sc.push_message(life, kind, value, extra);
                }
            }
            match *c {
                ScoreCall::TrickBook(id) => {
                    if !self.ai && self.fin.is_none() {
                        self.trick_book_checks.push(id);
                    }
                }
                ScoreCall::Announce(id, _) => {
                    let def = tricky_data::trickdef::TrickDef { words: id, flip: 0, spin: 0, rail: 0, plus: [0; 2], slot: [0; 2] };
                    let name = def.name().split_whitespace().collect::<Vec<_>>().join(" ");
                    if !name.is_empty() && !self.ai && self.fin.is_none() { self.landed.push(name.clone()); }
                    self.show_parts = vec![name];
                }
                // the chain bonus and big air; the labels are ours (STANDIN: the HUD's own text is not ported)
                ScoreCall::Message(_, 0xf, v, _) => self.show_parts.push(["1x COMBO", "2x COMBO", "3x COMBO", "4+ COMBO"][((v / 4000 - 1).clamp(0, 3)) as usize].to_string()),
                ScoreCall::Message(_, 0x10, _, _) => self.show_parts.push("BIG AIR BONUS".into()),
                ScoreCall::Message(_, 2 | 3, v, _) if v > 0 => {
                    let parts: Vec<String> = self.show_parts.drain(..).filter(|s| !s.is_empty()).collect();
                    self.last_trick = format!("{}  +{v}", parts.join(" + "));
                    self.trick_timer = 3.0;
                }
                _ => {}
            }
        }
        self.sync_score();
    }
    /// `Score_StartTrickChain` 0x156618 (a jump, or leaving a rail): the switch flag is the stance, `kind` rider+0x1dc
    /// (0 from snow, the rail's kind leaving one), `steep` `Jump_ApplyImpulse`'s steep lip; the share of a rail
    /// being left goes to the meter.
    fn begin_chain(&mut self, kind: u32, steep: bool) {
        let (share, calls) = self.sc.start_trick_chain(self.switch as u32, kind, steep as u32, 0, !self.ai);
        self.show(&calls);
        self.add_meter(share);
    }
    /// `Boarder_Wipeout` 0x11d830: down into the tumble; costs a tenth of the meter (`Score_Crash` 0x156de0), and a
    /// running uber window closes with the meter cut to two thirds.
    pub fn wipe_out(&mut self) { self.go_down(true); }
    /// A wipe-out on demand (TRICKY_CRASHAT checks): as if the landing went wrong.
    pub fn force_wipe(&mut self) { self.cause = "forced"; self.crash_kind = 0; self.wipe_out(); }
    pub fn go_down(&mut self, lose_meter: bool) {
        if self.crashed > 0.0 { return; }
        self.fall();
        // `Score_Crash` 0x156de0: the chain lost, the trick so far banked, −0.1 meter
        let (m, calls) = self.sc.crash(false);
        self.show(&calls);
        if lose_meter { self.add_meter(m); }
    }
    /// `Boarder_Wipeout` 0x11d830 itself: down, unscored (its callers score it).
    fn fall(&mut self) {
        if self.crashed > 0.0 { return; }
        // `Boarder_Wipeout` 0x11d830 → `Sfx_OnWipeout` 0x2181e8 with `Score_GetMultiplier` 0x155410 (the app's announcer)
        self.speech.push(RiderSpeech::Wipeout(crate::score::get_multiplier(self.sc.units)));
        self.last_trick = "CRASH".into();
        self.trick_timer = 2.0;
        // a crash in the middle of a trick in the uber window cuts the meter to two thirds and closes it
        let mid_trick = !self.grounded && (self.sc.units > 0.0 || self.spin.abs() > 1.0 || self.flip.abs() > 1.0 || self.sc.grabs[0] != 0);
        if !self.tricky() && self.uber_timer > 0.0 && mid_trick { self.boost = self.boost.min(0.66599226); self.uber_timer = 0.0; }
        self.crashed = 1.0;
        self.down_t = 0.0;
        self.getup = -1.0;
        self.wipe = None;
        self.recover = None;
        self.rail = None;
        // `Boarder_Wipeout` 0x11d830 order: `Boarder_SetState(0x13)` first (`SpinControl_Exit` 0x1029d0 folds any
        // remaining spin/flip into `att` and adjusts `pos`), then `Boarder_SetMotion(5)` -> `WipeoutMotion_Enter`
        // 0x10c198 (`Ragdoll_InitFromBoarder` 0x10dad8 on the live `CollBody` + `Wipeout_PlayImpactClip` 0x10f9a0)
        // immediately on the crash tick before `cPostAI::vf1` 0x114730 runs `Boarder_UpdatePose`.
        self.set_control(control_tick::WIPEOUT);
        self.set_motion(5);
        self.charge = 0.0;
        self.jump_c = 0.0;
        self.jump_delay = 0.0;
        self.uber = 0.0;
        self.grab = 0;
        self.wipe = Some(self.wipe_enter());
    }
    /// `Boarder_Stumble` 0x124dd0(rider, dir, quiet) (`hit::stumble`, checked): knocked along the unit `dir` (game axes)
    /// without going down. Unless already in the bump state 2 or `quiet`, −0.02 to the meter; in cruise (3) or prewind
    /// (0xe) a stumble clip by the side it came from (the fast ones with a turn for the bump state, +0x618),
    /// `Speech_OnStumble` 0x235398 and `Boarder_SetState`(2).
    pub fn stumble(&mut self, dir: [f32; 4], quiet: bool) {
        let o = self.game_attitude();
        let vel = ground_tick::to_game(self.vel, 100.0, 0.0);
        if self.stumble_calls(dir, quiet, self.ctl, &o, vel) {
            self.set_control(control_tick::BUMP);
        }
    }
    /// [`Rider::stumble`]'s body on a given state, attitude (+0x180 forward, +0x190 side) and velocity (+0x150, cm/s):
    /// true when it goes on to `Boarder_SetState`(2), which the caller does.
    pub(crate) fn stumble_calls(&mut self, dir: [f32; 4], quiet: bool, state: u32, o: &orient::Orient, vel: [f32; 4]) -> bool {
        let sr = crate::hit::StumbleRider { state, forward: o.fwd, vel, side: o.side, switch: self.stance() != 0 };
        let mut calls = Vec::new();
        crate::hit::stumble(&sr, dir, quiet, &mut crate::rand::rand_game, &mut calls);
        let mut bump = false;
        for c in calls {
            match c {
                crate::hit::StumbleCall::Meter => self.add_meter(f32::from_bits(0xbca3_f553)),
                crate::hit::StumbleCall::Lean(a) => self.bump = crate::control::Bump { turn: a, done: 0.0 },
                crate::hit::StumbleCall::Clip(clip) => {
                    if let Some(a) = &self.anim {
                        a.play_clip(clip, 0, 5, &mut crate::rand::rand_game);
                    }
                }
                crate::hit::StumbleCall::Speech { fast } => {
                    self.speech.push(RiderSpeech::Stumble { fast });
                    bump = true;
                }
            }
        }
        bump
    }
    /// In the bump state (2): knocked off balance by a stumble, until its clip ends
    pub fn stumbling(&self) -> bool {
        self.ctl == control_tick::BUMP
    }
    /// The attitude rider+0x170 as the game has it now: the port's `att`, on the snow the game's own ground tick's
    /// (`GroundMotion_Update` 0x10a0d8, the game-side rider in `gm`), else the one a placement makes from the heading
    pub fn game_attitude(&self) -> orient::Orient {
        match (&self.att, &self.gm) {
            (Some((o, _)), _) => *o,
            (None, Some(c)) if self.grounded && c.is_at(self.pos, self.yaw) => c.attitude(),
            _ => orient::placed_attitude(placed_heading(self.yaw), None),
        }
    }
    /// `SpinState_StartFromStick` 0x102158 in mid-air: the trick so far is named and counted toward repeats
    /// (`Score_CommitAndRestartChain`), a new chain starts and the rest is a "Late" trick.
    pub fn bank_late(&mut self) {
        let a = (self.switch != self.data.goofy) as u32;
        let (m, calls) = self.sc.commit_and_restart_chain(a, !self.ai);
        self.show(&calls);
        self.add_meter(m);
        self.grab_done = [false; 16];
        self.grab_tweaked = [false; 16];
        // STANDIN: the spin and flip count again from here (the original's rider+0x1d0/+0x1d4 at a restart is
        // not read yet)
        self.spin_base = self.spin;
        self.flip_base = self.flip;
        self.late = true;
    }
    /// Called when the board touches down: onto snow (`AirMotion_Update` 0x108378: `Score_LandTrick`(0, landing
    /// switch, normal z < 0.7)) or onto a rail (`Rail_TryCapture` 0x125cb8: `Score_LandTrick`(rail kind, stance, 0)).
    pub fn land(&mut self, rail: Option<u32>) {
        // the spin-boost is spent on the jump it was used for
        if self.spin_used { self.spin_timer = 0.0; self.spin_used = false; }
        let tau = std::f32::consts::TAU;
        let off = (self.flip.rem_euclid(tau)).min(tau - self.flip.rem_euclid(tau));
        if rail.is_none() && (off > self.stats.crash_pitch() || !self.grab_safe()) {
            // too far from upright, or grab/tweak/uber clip short of marker 4 (`Landing_CheckAngles` 0x12ba78): wipe out
            self.crash_kind = if self.flip < -0.5 { 1 } else { 0 };
            if std::env::var("TRICKY_AIDBG").is_ok() { println!("    landing: flip {:.2} off {:.2} limit {:.2} spin {:.2} grab {} hold {:.2} uber {:.2}", self.flip, off, self.stats.crash_pitch(), self.spin, self.grab, self.grab_hold, self.uber); }
            let in_uber = self.uber > 0.0 || self.trick_ctl.clip_type == 0x10 || self.anim.as_ref().is_some_and(|a| a.clip_type(0) == 0x10);
            self.cause = if off > self.stats.crash_pitch() { "landing angle" } else if in_uber { "uber" } else { "grab" };
            self.wipe_out();
        } else {
            // a grab still held is let go as the board lands
            self.release_grab();
            let (kind, a, b) = match rail {
                Some(k) => (k, (self.switch != self.data.goofy) as u32, 0),
                None => (0, self.switch as u32, (self.normal.y < 0.7) as u32),
            };
            if std::env::var("TRICKY_SCOREDBG").is_ok() { println!("    land: spin {:.3} base {:.3} flip {:.3} base {:.3} goofy {} switch {} sc.spin {} sc.flip {} x10 {} x20 {} grabs {:?}", self.spin, self.spin_base, self.flip, self.flip_base, self.data.goofy, self.switch, self.sc.spin, self.sc.flip, self.sc.x10, self.sc.x20, self.sc.grabs); }
            let before = self.sc.x88;
            let (share, calls) = self.sc.land_trick(kind, a, b);
            self.show(&calls);
            self.add_meter(share);
            // `AirMotion_Update` at 0x109170: an uber trick counted (+0x58a8 up) on a landing from the air, Tricky
            // on and under six before: `Speech_OnAirTime` 0x233448
            if rail.is_none() && before < self.sc.x88 && self.tricky() && before < 6 {
                self.speech.push(RiderSpeech::AirTime);
            }
            self.multiplier = 1;
        }
        self.from_rail = false;
        self.clear_air();
    }
    pub fn pick_multiplier(&mut self, m: u32) {
        // `Pickup_Multiplier` 0x11e660 counts it in show-off for a rider whose +0x424 is 1 or 3. STANDIN: that
        // word is taken to be in the air or on a rail (not confirmed)
        if self.grounded || !self.showoff { return; }
        self.multiplier = self.multiplier.max(m);
        let _ = self.sc.set_pickup_multiplier(m as f32);
        self.last_trick = format!("x{m} on your next trick");
        self.trick_timer = 2.0;
    }
    /// The gold speed-boost pickup: five seconds of full boost (`Boarder_SetSpeedBoostTimer`).
    pub fn pick_speed(&mut self, secs: f32) {
        self.speed_timer = self.speed_timer.max(secs);
        self.last_trick = "SPEED BOOST".into();
        self.trick_timer = 2.0;
    }
    /// The red/green trick-boost pickup: fifteen seconds of faster spins (`Boarder_SetSpinBoostZone`).
    pub fn pick_spin(&mut self, secs: f32) {
        self.spin_timer = self.spin_timer.max(secs);
        self.last_trick = "TRICK BOOST".into();
        self.trick_timer = 2.0;
    }
    /// The level scripts' boosts, teleports (op 0x18) and pickups; true on a teleport. A boost is `cBoostNode`'s
    /// Update (0x140688): a rider whose collision body its object's mesh hits (`cWorldBoarder`(rider+0x470, 1),
    /// `WorldNode_RayCast` 0x13aad0 > 0, on the course's collision, [`Rider::bind_body`]) gets its push (vf27
    /// 0x140838, `boosts.rs`): `d` = target − v·dir, when positive v += dir·d·rate per second (the game's d·rate/60
    /// a frame), never slowed, whatever the rider is doing. Nothing else lifts a rider off the ground: the ground
    /// tick's height test takes off (`GroundMotion_Update` 0x10a0d8, row E7c3g).
    /// STANDIN: the broadphase is the pad's box (round the object's meshes) against the body's bounding sphere's,
    /// for the boost's box in the game's broadphase (+0x70); without the course, the pad's box round the body
    /// point. Teleports and pickups are the pad's box round the body point, for their controllers (rows E9b2, E9c).
    pub fn apply_pads(&mut self, world: &CollisionWorld, dt: f32) -> bool {
        use crate::collide::PadKind;
        let point = self.pos + Vec3::Y * 0.8;
        let near = |p: &crate::collide::Pad| !(point.cmplt(p.lo - 0.3).any() || point.cmpgt(p.hi + 0.3).any());
        let mut body = None;
        for p in &world.pads {
            match p.kind {
                PadKind::Boost { dir, target, gain, inst } => {
                    let touching = match (&world.course, inst) {
                        (Some(course), Some(o)) => {
                            let b = body.get_or_insert_with(|| self.bind_body());
                            let (c, r) = (Vec3::new(b.center[0], b.center[2], -b.center[1]) * 0.01, b.radius * 0.01);
                            let overlap = !(c.cmplt(p.lo - r).any() || c.cmpgt(p.hi + r).any());
                            overlap && {
                                let mut q = crate::worldboarder::WorldBoarder::new(b, 1);
                                course.ray_cast_instance(&mut q, o as usize).0 > 0.0
                            }
                        }
                        _ => near(p),
                    };
                    let d = target - self.vel.dot(dir);
                    if touching && d > 0.0 { self.vel += dir * (d * gain * dt); }
                }
                // `Boarder_TeleportToInstance` 0x11a098 (`teleport::teleport_target`): the place by the rider's
                // slot, then `Boarder_PlaceAt` with no velocity
                PadKind::Teleport { places, heading } if near(p) => {
                    self.respawn_heading(places[self.slot.min(5) as usize], heading);
                    self.vel = Vec3::ZERO;
                    return true;
                }
                PadKind::Pickup { mult, speed, spin } if near(p) => {
                    if let Some(m) = mult { if self.multiplier < m as u32 { self.pick_multiplier(m as u32); } }
                    if let Some(s) = speed { if self.speed_timer < s - 0.5 { self.pick_speed(s); } }
                    if let Some(s) = spin { if self.spin_timer < s - 0.5 { self.pick_spin(s); } }
                }
                _ => {}
            }
        }
        false
    }
    /// Script op 0xf (`Pickup_Meter` 0x11e958): straight onto the meter, in show-off only.
    pub fn pick_boost(&mut self, amount: f32) { if self.showoff { self.add_meter(amount); } }
    /// Six landed uber tricks spell TRICKY: boost no longer runs out.
    /// `Boarder_StartCelebrate` 0x11f3b8(amount, rider, 1): +0x34 the amount, +0x30 −1, +0x2c the race's tick.
    /// STANDIN: the rider's own tick count (`anim_tick`, one a step) for the race's (gApp+0x730 → +0x1c → +0x18): only
    /// the ticks since are read
    pub fn start_celebrate(&mut self, amount: f32) {
        self.celebrate_amt = amount;
        self.disappointed = -1;
        self.celebrate = self.anim_tick;
    }
    /// `Boarder_StartDisappointed` 0x11f3f8(rider, 1): +0x2c −1, +0x30 the race's tick (as [`Self::start_celebrate`])
    pub fn start_disappointed(&mut self) {
        self.celebrate = -1;
        self.disappointed = self.anim_tick;
    }
    pub fn tricky(&self) -> bool { crate::boarder::is_tricky(self.sc.x88) }
    /// Uber tricks can be started (the meter was filled in the last twenty seconds, or TRICKY).
    pub fn uber_ready(&self) -> bool { self.uber_timer > 0.0 || self.tricky() }
    /// Leaving a rail (`RailSlideMotion_Update` 0x10b0d0): the rail is scored as the chain's trick and a new chain
    /// begins (`Score_StartTrickChain`(stance, rail kind)).
    pub fn end_grind(&mut self) {
        if self.grind_time > 0.0 {
            let kind = self.rail_kind;
            self.begin_chain(kind, false);
            self.from_rail = true;
        }
        self.rail_halves = 0;
        self.grind_time = 0.0;
        self.rail_spun = 0.0;
        self.rail_side = 0.0;
    }

    /// A change of stance as the game's own routines make it (`ChangeFakieControl_Enter` 0x103eb8,
    /// `RailSlideControl_SwitchStance` 0x107fc8; `states.rs`): with the switch flag, the steer (+0x214) and the lean
    /// value (+0x244) change sign. The turn of the board itself stays the caller's (board row G20b2).
    ///
    /// The animation turns with the board as in `ChangeFakieControl_Enter` (0x103f00..0x103f90): every clip layer
    /// turned by π (`AnimCtl_TurnAllLayers` 0x15eef8) and the facing new clips take (rider+0x46e0, ctl+0x20) set to
    /// the stance's angle, π or 0 wrapped to −π..π (`Landing_ChooseState` 0x109308 sets the same on its alpine
    /// half turn). Without it a rider riding switch kept looking back along the board.
    pub(crate) fn set_switch(&mut self, switch: bool) {
        if switch != self.switch {
            self.switch = switch;
            self.steer = -self.steer;
            self.lean[0] = -self.lean[0];
            self.anim_switch(switch);
        }
    }

    /// The animation's part of a change of stance (see [`Self::set_switch`]): the stance word (+0x46d4) on the
    /// controller and on every layer, the layers turned by π, the facing set to the stance's.
    pub(crate) fn anim_switch(&self, switch: bool) {
        if let Some(a) = &self.anim {
            let stance = (switch != self.data.goofy) as u32;
            a.set_stance(stance);
            a.set_all_layers_stance(stance);
            a.turn_all_layers(f32::from_bits(0x4049_0fdb));
            a.set_facing(crate::gate::stance_facing(stance));
        }
    }

    /// The stance word rider+0x1b4 as the game keeps it (absolute: 0 or 1, the natural stance stats+0x40 when not
    /// riding switch); what the animation controller's +0x14 and its facing follow
    pub fn stance(&self) -> u32 {
        (self.switch != self.data.goofy) as u32
    }

    /// `Boarder_PlaceAtStart` 0x11a840(rider, gate) after the placement it starts with (`cBoarder::vf8` 0x116ab8, the
    /// host's `aiglue::gate_place` and [`Self::respawn`]): the feet's bindings taken again, the animation reset, the
    /// natural stance and its facing, then in the gate the gate clip 0x1fc with the lean zeroed and the body offset
    /// (`gate::place_at_start`, checked in `tests/place_at_start.rs`), else clip 0; then the idle clip.
    pub fn place_at_start(&mut self, gate: bool) {
        let character = RIDERS.iter().position(|r| r.name == self.data.name).unwrap_or(0) as i32;
        let st = crate::gate::place_at_start(self.data.goofy as u32, character, self.stats.scale, gate);
        self.switch = false;
        if let Some(a) = &self.anim {
            a.bind_feet();
            a.set_stance(st.stance);
            a.set_facing(st.facing);
            for clip in st.clips {
                a.play_clip(clip, 0, 5, &mut crate::rand::rand_game);
            }
        }
        if st.lean_cleared {
            self.gate_p = 0.0;
            self.gate_rate = 0.0;
            self.gate_target = 0.0;
        }
        self.body_off = st.body;
        // `cBoarder::vf8` 0x116ab8 (0x116da8..0x116db8) leaves the rider in motion 4 and state 1, where no control
        // state plays a clip over the gate's (and `Boarder_UpdatePose` 0x129628 keeps the legs' IK while layer 0
        // plays 0x1fc); the port's scripted state is that state 1, until `set_start_state`
        self.set_motion(4);
        self.set_control(control_tick::SCRIPTED);
        // (`place_start` leaves no speed: the launch pushes only a rider at exactly no speed)
        self.vel = Vec3::ZERO;
        if let Some(a) = self.anim.clone() {
            a.sync_rider(&self.anim_inputs());
            a.update_layers(0.0, &mut crate::rand::rand_game);
            a.update_pose(&self.pose_update_in());
        }
    }

    /// The board meets the snow (`Landing_ChooseState` 0x109308). The original only scales the speed for a crooked or tilted
    /// landing (edge grip then turns the board); a board coming down tail-first is turned round
    /// and the rider is switch.
    pub fn touch_down(&mut self) {
        use std::f32::consts::{FRAC_PI_2, PI, TAU};
        let wrap = |mut a: f32| { while a > PI { a -= TAU; } while a < -PI { a += TAU; } a };
        let hv = Vec3::new(self.vel.x, 0.0, self.vel.z);
        self.land_kind = 0;
        if hv.length() > 2.0 {
            let travel = f32::atan2(-hv.x, -hv.z);
            let mut d = wrap(self.yaw - travel);
            if d.abs() > FRAC_PI_2 {
                self.set_switch(!self.switch);
                self.yaw += PI;
                d = wrap(d + PI);
            }
            self.vel *= 1.1136 - 0.2603 * d.abs().clamp(25f32.to_radians(), 80f32.to_radians());
            if d.abs() >= 25f32.to_radians() { self.land_kind = if d > 0.0 { 1 } else { 2 }; }
        }
        let off = self.flip.rem_euclid(TAU).min(TAU - self.flip.rem_euclid(TAU));
        if off > 25f32.to_radians() { self.land_kind = 3; }
        self.vel *= 1.0643 - 0.2454 * off.clamp(15f32.to_radians(), 50f32.to_radians());
    }
    /// `AirMotion_Update` 0x108378 post-landing (`0x108a90..0x1092a0`, row E8r): clears `predict.t_land`, sets
    /// `LandNormalControl` crouch (`AirMotion_SetFallScale` 0x1049a0), adds impact rumble (`virtual_6c`,
    /// `vn * -0.00072000007`), blends out layer-1 type `0x1a` clip, runs `Landing_CheckAngles` 0x12ba78 (with
    /// `Boarder_SetState(1)` -> `SpinControl_Exit` 0x1029d0 folding `spin`/`flip` into `att` before angle check),
    /// then either crashes (`Boarder_Wipeout` + `Score_Crash` + `Boarder_AddMeter`) or runs `Landing_ChooseState`
    /// 0x109308, the two landing slow-down factors directly on `vel`, `Score_LandTrick` -> `Boarder_AddMeter`,
    /// `Speech_OnAirTime` / celebration counter, and `Boarder_SpawnLandingPuffs`.
    fn finish_course_landing(&mut self, hit: ground_tick::CourseLanding) {
        use std::f32::consts::{FRAC_PI_2, PI};
        let k = |b: u32| f32::from_bits(b);
        self.predict.t_land = 0.0;
        self.land_time = 0.0;
        // `AirMotion_SetFallScale` 0x1049a0
        self.land_normal_ctl.crouch = (hit.vn * -0.000_450_000_02).clamp(0.25, 1.0);
        // `AirMotion_Update` virtual +0x6c (`cPlayer::vf12` 0x153350 -> `Rumble_Add` 0x150be8)
        self.rumble_add(hit.vn * k(0xba3c_be63));
        if let Some(a) = &self.anim {
            if a.clip_type(1) == 0x1a {
                a.blend_out_all();
            }
        }
        let (clip_type, clip_flag4) = if let Some(a) = &self.anim {
            (a.clip_type(0) as i64, a.test_flag(4, 0))
        } else if self.trick_ctl.clip_type != 8 {
            (self.trick_ctl.clip_type as i64, self.trick_ctl.flag(4))
        } else if !self.grab_safe() {
            (0xe, false)
        } else {
            (0, false)
        };
        let early_grab = matches!(clip_type, 0xe..=0x10) && !clip_flag4;
        let early_surface = matches!(hit.surface, 0 | 6 | 10) && self.tube_class == u8::MAX;
        if early_grab || early_surface {
            self.land_fall = -hit.vn;
            self.crash_at = Some((ground_tick::port_dir(hit.down_point) * 0.01, ground_tick::port_dir(hit.down_normal)));
            self.crash_kind = 0;
            self.cause = if early_grab { "grab" } else { "surface" };
            self.wipe_out();
            return;
        }
        // `Landing_CheckAngles` 0x12ba78 calls `Boarder_SetState(1)` after its early outs, which invokes
        // `SpinControl_Exit` 0x1029d0 folding any remaining `spin`/`flip` into `att` (`rider+0x170..+0x1b0`).
        self.fold_spin_into_att();
        let o = match self.att {
            Some((o, _)) => o,
            None => orient::placed_attitude(placed_heading(self.yaw), None),
        };
        let st = crate::landing::LandingState {
            clip_type,
            clip_flag4,
            surface: if self.tube_class != u8::MAX && matches!(hit.surface, 6 | 10) { 1 } else { hit.surface as u32 },
            board: o.fwd,
            vel: ground_tick::to_game(self.vel, 100.0, 0.0),
            up: o.up,
            stability: self.stats.bytes[8],
        };
        let Some(l) = crate::landing::check_angles(&st, hit.probe_normal).filter(|l| l.ok) else {
            self.land_fall = -hit.vn;
            self.crash_at = Some((ground_tick::port_dir(hit.down_point) * 0.01, ground_tick::port_dir(hit.down_normal)));
            self.crash_kind = 0;
            self.cause = "landing angle";
            self.wipe_out();
            return;
        };
        self.land_fall = -hit.vn;
        self.air_side = l.side;
        if self.spin_used {
            self.spin_timer = 0.0;
            self.spin_used = false;
        }
        self.release_grab();
        let mut switch_land = self.switch != self.data.goofy;
        if FRAC_PI_2 < l.pitch.abs() {
            switch_land = !switch_land;
        }
        let stance = self.data.goofy as u32;
        let c = crate::landing::choose_state(
            &crate::landing::ChooseState { clip_type, class: self.stats.kind as u32, switch: (self.switch != self.data.goofy) as u32, stance },
            l.pitch,
            l.roll,
            hit.vn,
        );
        self.set_motion(2);
        if let Some((new_sw, turn_rad)) = c.turned {
            // Alpine board landing backwards: half turn π about board up, layers rotated, switch toggled
            let (s, co) = crate::math::sin_cos(PI * 0.5);
            let dq = [co, s * o.up[0], s * o.up[1], s * o.up[2]];
            let mut o2 = o;
            o2.q = orient::quat_multiply(dq, o.q);
            orient::update_orientation(&mut o2);
            self.yaw = wrap(self.yaw + PI);
            self.att = Some((o2, self.yaw));
            // `set_switch` turns the clip layers by π and sets the facing (rider+0x46e0) to `turn_rad`'s rule
            let _ = turn_rad;
            self.set_switch((new_sw != 0) != self.data.goofy);
        }
        // (non-alpine: no turn here, `Landing_ChooseState` plays the backward clip; the first ground tick reverts the
        // board, state 4 `ChangeFakieControl_Enter` 0x103eb8, row G20c3f)
        let (lo, hi) = (k(0x3e86_0a92), k(0x3f5f_66f3));
        let g = l.roll.abs().clamp(lo, hi);
        if lo < g {
            self.vel *= g * k(0xbe7b_4efa) + k(0x3f88_395b);
        }
        let (lo, hi) = (k(0x3edf_66f3), k(0x3fb2_b8c2));
        let g = l.pitch.abs().clamp(lo, hi);
        if lo < g {
            self.vel *= g * k(0xbe85_4942) + k(0x3f8e_8a0d);
        }
        let deg25 = 25f32.to_radians();
        self.land_kind = if deg25 < l.roll.abs() { 3 } else if deg25 < l.pitch.abs() && l.pitch.abs() < PI - deg25 { 1 } else { 0 };
        self.hard_land = if c.state == 0xb { crate::rider::wipeout::clip_frames(c.clip as u16, self.stats.kind as u8) / 30.0 } else { 0.0 };
        if let Some(a) = &self.anim {
            a.reset_trick_clips();
            a.play_clip(c.clip, 0, 5, &mut crate::rand::rand_game);
        }
        if c.grab_reset {
            self.rec.crouch = [1.0, 0.0, 1.0];
            self.rec.brake = [0.0; 3];
            self.rec.steer = [0.0; 3];
            self.crouch_v = 1.0;
            self.brake_v = 0.0;
            self.steer = 0.0;
        }
        self.set_control(c.state);
        // `Score_LandTrick` 0x155f28 -> `Boarder_AddMeter` 0x11b018 + `Speech_OnAirTime` 0x233448
        let before = self.sc.x88;
        let steep = (hit.probe_normal[2] < k(0x3f33_3333)) as u32;
        let (share, calls) = self.sc.land_trick(0, switch_land as u32, steep);
        self.show(&calls);
        self.add_meter(share);
        if before < self.sc.x88 {
            // (0x10914c) a new trick landed: `Boarder_StartCelebrate`(100)
            self.start_celebrate(100.0);
            if self.tricky() && before < 6 {
                self.speech.push(RiderSpeech::AirTime);
            }
            self.celebrate_idx = (self.celebrate_idx + 1) % 4;
        } else if CELEBRATE_AT[(self.level as usize).min(9)] < share {
            // (0x1091b4..0x1091dc) the landing's share past the level's threshold (0x3625c8)
            self.start_celebrate(share);
        }
        self.multiplier = 1;
        self.land_puffs_vn = Some(hit.vn);
        self.from_rail = false;
        self.clear_air();
    }
    /// Shoved over by another rider: `dv` the velocity change of the shove (m/s). A knock-down is scored as
    /// `Boarder_ScoreCrash` does (the trick banked; the meter only with `lose_meter`). Returns true if it put the
    /// rider down.
    pub fn take_hit(&mut self, dv: Vec3, lose_meter: bool) -> bool {
        let m = dv.length();
        if m <= 0.0 { return false; }
        let down = self.hit(m * 100.0, dv / m, true);
        if down {
            let (k, calls) = self.sc.crash(false);
            self.show(&calls);
            if lose_meter { self.add_meter(k); }
        }
        down
    }
    /// `Boarder_RiderHit` 0x124920, exact (`hit::rider_hit`, checked): a hit of `speed` (cm/s, signed) along the
    /// unit `dir` from a rider shoving (`shove`) or not. Over 733.97 cm/s it puts the rider down (unscored: the
    /// caller scores it), always on a rail, never in the air when the hit is upward; over 167.32 it is a stumble.
    /// STANDIN: the pair record the game keeps per pair of riders (where the wipe-out goes, the angle for the hop
    /// into the air) is not kept, so the hop never happens; the game mode is not knockdown practice; the push's
    /// virtual (+0x6c) is not called.
    pub fn hit(&mut self, speed: f32, dir: Vec3, shove: bool) -> bool {
        if self.crashed > 0.0 { return false; }
        let g = |v: Vec3, k: f32, w: f32| [v.x * k, v.z * k, v.y * k, w];
        let mut h = crate::hit::HitRider {
            heading: self.yaw,
            pos: g(self.pos, 100.0, 1.0),
            vel: g(self.vel, 100.0, 0.0),
            normal: g(self.normal, 1.0, 0.0),
            motion: if self.rail.is_some() { 3 } else if self.grounded { 2 } else { 1 },
            crouch: self.crouch_v,
        };
        let mut calls = Vec::new();
        let down = crate::hit::rider_hit(speed, g(dir, 1.0, 0.0), [0.0, self.yaw + std::f32::consts::PI], false, shove, &mut h, &mut calls);
        self.vel = Vec3::new(h.vel[0], h.vel[2], h.vel[1]) / 100.0;
        for c in calls {
            match c {
                crate::hit::HitCall::Stumble { shove } => {
                    // `Boarder_RiderHit` 0x124920 (0x124d34): along the hit's direction
                    self.stumble(ground_tick::to_game(dir, 1.0, 0.0), false);
                    if self.hit_by != u32::MAX { self.speech.push(RiderSpeech::Hit { by: self.hit_by, which: !shove, crash: false }); }
                }
                crate::hit::HitCall::Wipeout { dir: d, shove, .. } => {
                    let d = Vec3::new(d[0], d[2], d[1]);
                    self.crash_kind = if d.dot(Vec3::new(self.yaw.cos(), 0.0, -self.yaw.sin())) > 0.0 { 3 } else { 2 };
                    self.fall();
                    if self.hit_by != u32::MAX { self.speech.push(RiderSpeech::Hit { by: self.hit_by, which: !shove, crash: true }); }
                }
                _ => {}
            }
        }
        down
    }
    /// `Boarder_ScoreKnockdown` 0x11e9a0: this rider put another down: a knock-down message and a full meter.
    pub fn knocked_someone(&mut self) {
        let call = self.sc.msg_knockdown();
        self.show(&[call]);
        self.add_meter(1.0);
    }
    /// The score functions' calls, for the HUD (as the rider shows its own).
    pub fn score_calls(&mut self, calls: &[ScoreCall]) {
        self.show(calls);
    }
    /// `Boarder_GetSpeedStat` 0x11d7b0: the rider's weight in a collision: weight × (0.79599 + 2.145779 × the
    /// stability byte / 255), × (1 + 8 × the boost level).
    pub fn speed_stat(&self) -> f32 {
        let m = stat_byte_w(self.stats.weight) as f32 * (self.stats.bytes[crate::stats::STABILITY] as f32 * 2.145_779 * 0.003_921_569 + 0.795_99);
        let lvl = if self.boosting { self.boost_level() } else { 0.0 };
        lvl * 7.999_995 * m + m
    }
    /// Crossing the line puts the rider in the finish state, whoever is riding.
    pub fn start_finish(&mut self, win: bool) {
        if self.fin.is_none() { self.fin = Some((if self.vel.length() > 2.7778 { 0 } else { 1 }, 0.0, win)); }
    }
    /// The finish state's controls: hard on the brake, then nothing (the pad is ignored).
    pub fn finish_input(&self, input: Input) -> Input {
        match self.fin {
            Some((0, ..)) => Input { brake: true, ..Default::default() },
            Some(_) => Input::default(),
            None => input,
        }
    }
    /// After the physics step: brake until under 10 km/h, then lose 7% a tick to a stop and stand
    /// there (each stage gives up after 5 s).
    pub fn finish_after(&mut self, dt: f32) {
        let Some((sub, t, win)) = self.fin else { return };
        let t = t + dt;
        let timeout = t > 301.0 / 60.0;
        let sub = match sub {
            0 if self.vel.length() < 2.7778 || timeout || self.crashed > 0.0 => 1,
            1 => {
                if self.grounded { self.vel *= 0.93f32.powf(dt * 60.0); }
                if (self.grounded && self.vel.length() < 0.3) || timeout { 2 } else { 1 }
            }
            s => s,
        };
        if sub >= 2 && self.crashed <= 0.0 { self.vel = Vec3::ZERO; }
        self.fin = Some((sub, t, win));
    }
    /// `Boarder_IsFinishedAndStopped`: stopped, and 4 s since the line.
    pub fn finished_and_stopped(&self) -> bool { matches!(self.fin, Some((s, t, _)) if s >= 2 && t > 4.0) }
    pub fn knock_down(&mut self, push: Vec3) {
        if self.crashed > 0.0 { return; }
        self.crash_kind = if push.dot(Vec3::new(self.yaw.cos(), 0.0, -self.yaw.sin())) > 0.0 { 3 } else { 2 };
        self.vel += push;
        self.go_down(false);
    }
    /// Which way the body faces: the board's heading, turned round when riding switch.
    pub fn facing(&self) -> f32 { if self.switch { self.yaw + std::f32::consts::PI } else { self.yaw } }
    pub fn jump_speed(&self, c: f32) -> f32 { self.stats.jump(c, self.vel.length()) }
    /// `Jump_ApplyImpulse` 0x1284e0, exact (`jump::jump_impulse`, checked): the jump's velocity from the crouch `c`,
    /// the jump stat, the speed, the ground normal, the board's forward and (off a rail) its up, at least 630.8786
    /// cm/s; a steep lip leans it along the lip. Returns the steep-lip flag `Score_StartTrickChain` gets.
    /// STANDIN: rider+0x208 (taken off the crouch) as 0, the stat byte from our 0..1 attribute.
    fn apply_jump(&mut self, c: f32, normal: Vec3, forward: Vec3, up: Vec3, rail: bool) -> bool {
        let g = |v: Vec3, k: f32| [v.x * k, v.z * k, v.y * k, 0.0];
        let s = crate::jump::JumpState {
            crouch: c,
            x208: 0.0,
            vel: g(self.vel, 100.0),
            jump_stat: self.stats.bytes[crate::stats::JUMP],
            motion: if rail { 3 } else { 0 },
            up: g(up, 1.0),
            normal: g(normal, 1.0),
            forward: g(forward, 1.0),
        };
        let (v, steep) = crate::jump::jump_impulse(f32::from_bits(0x441d_b83b), &s);
        if std::env::var("TRICKY_JUMPDBG").is_ok() { println!("    jump: c {c:.2} rail {rail} steep {steep} normal {normal:.2?} fwd {forward:.2?} vel {:.2?} -> {:.2?}", self.vel, Vec3::new(v[0], v[2], v[1]) / 100.0); }
        self.vel = Vec3::new(v[0], v[2], v[1]) / 100.0;
        steep
    }
    /// Leaving the snow (`SpinState_Enter`): the wind-up decides the rotation band for this jump.
    pub fn take_off(&mut self) {
        // a spin-boost makes this takeoff's rotation 1.6x as fast
        self.spin_used = self.spin_timer > 0.0;
        let k = 11.517 * self.stats.spin_scale() * if self.spin_used { 1.6 } else { 1.0 };
        let fakie = if self.switch { 0.8 } else { 1.0 };
        let w_s = k * self.wind * fakie * if self.stats.alpine { 2.0 / 3.0 } else { 1.0 };
        let w_f = k * 2.0 / 3.0 * self.wind_flip * fakie;
        self.spin_ax = Axis::start(w_s);
        self.flip_ax = Axis::start(w_f);
        self.air_mode2 = false;
        self.switch_takeoff = self.switch;
        self.takeoff_wind = (self.wind, self.wind_flip);
        self.wind = 0.0;
        self.wind_flip = 0.0;
        self.charge = 0.0;
        self.grounded = false;
        self.set_motion(1);
        self.air_time = 0.0;
        // the board's attitude is the game's own through the jump (row G20c3c): the quaternion rider+0x170 and the
        // axes +0x180..+0x1b0 are not touched in the air (the spin and flip are the separate angles +0x1d0 and
        // +0x1d4), so what the ground tick that took off left is what the landing's first tick starts from
        // (`seed_ground`). Taken from the game-side rider when the port has not moved the rider since; a take-off
        // with none (from the air, a rail) keeps what the rider already keeps.
        if let Some(c) = self.gm.take() {
            if c.is_at(self.pos, self.yaw) {
                self.att = Some((c.attitude(), self.yaw));
            }
        }
    }
    /// Crouching for a jump (`PrewindState_Update` 0x1050e8): the crouch and the wind-up follow their targets
    /// at the original's rates.
    pub fn prewind(&mut self, input: &Input, dt: f32) {
        // twice as quick on a rail (0x40800846 = 4.001 there)
        let rate = if self.rail.is_some() { 4.001 } else { 2.0005 } * crate::boarder::windup_factor(self.stats.bytes[crate::stats::WINDUP]);
        let slew = |cur: &mut f32, target: f32| { let step = (target - *cur).abs() * rate * dt; *cur += (target - *cur).clamp(-step, step); };
        slew(&mut self.wind, input.wind.unwrap_or(input.steer));
        slew(&mut self.wind_flip, input.flip);
    }
    /// The trick row the held shoulder buttons select, if any.
    pub fn grab_row(&self) -> Option<&'static crate::trickdata::Row> { (self.grab as usize).checked_sub(1).and_then(|i| self.data.rows.get(i)) }

    /// Board direction along the current surface.
    /// Which way the rider's feet-to-head points: the snow's normal when riding, tipped by the
    /// flip in the air.
    pub fn board_up(&self) -> Vec3 {
        if self.grounded || self.rail.is_some() { return self.normal; }
        let f = heading(self.yaw);
        Vec3::Y * self.flip.cos() - f * self.flip.sin()
    }
    pub fn forward(&self) -> Vec3 {
        let h = heading(self.yaw);
        (h - self.normal * h.dot(self.normal)).normalize_or(h)
    }
    /// Boost thrust level from the meter (1, 0.6, 0.25) when boosting, else 0.
    pub fn boost_level(&self) -> f32 { if self.boost > 0.666 || self.tricky() { 1.0 } else if self.boost > 0.3336 { 0.6013 } else { 0.25 } }

    /// `AirMotion_Enter` 0x108310: predicts the flight (`AirPredict_AtTakeoff` 0x123b10, its rays `cWorldLine`(0, …,
    /// 0)) before `Sfx_OnAirEnter` 0x2174f8 reads it. `kind`: whether the control state +0x428 was already 0xd
    /// (`NATURAL_AIR`) as the motion was entered.
    fn air_enter(&mut self, world: &CollisionWorld, kind: u32) {
        // (STANDIN without the course's collision, a levels folder: the drawn mesh's ground, as the wipe-out's)
        let mut ray = |a: [f32; 4], b: [f32; 4]| match &world.course {
            Some(course) => {
                let mut q = crate::worldline::WorldLine::new(0.0, a, b, 0);
                let (t, h) = course.ray_cast(&mut q, world.showoff, None, &|i| world.course_skips(i));
                let h = h.filter(|_| t >= 0.0);
                (t, crate::air::RayHit { point: h.as_ref().map_or([0.0; 4], |h| h.pos), normal: h.as_ref().map_or([0.0; 4], |h| h.normal), word: h.as_ref().map_or(0, |h| h.surface as u32) })
            }
            None => {
                let (t, o) = wipeout::mesh_line(world, a, b);
                (t, crate::air::RayHit { point: o.pos, normal: o.normal, word: o.x30[1] })
            }
        };
        let p = crate::air::predict_at_takeoff(ground_tick::to_game(self.pos, 100.0, 1.0), ground_tick::to_game(self.vel, 100.0, 0.0), ground_tick::game_dir(self.normal), &mut ray);
        self.predict = p;
        self.land_time = p.t_land;
        (self.land_point, self.land_vel, self.land_word, self.land_normal) = (p.point, p.vel, p.word, p.normal);
        self.takeoffs = self.takeoffs.wrapping_add(1);
        self.speech.push(RiderSpeech::AirEnter { kind, air: self.land_time, up: self.vel.y * 100.0 });
    }

    /// One tick, unified under `cBoarder::vf7` 0x117198 (`boarder_tick::boarder_tick`, row G1i2c): eases the records,
    /// height, pitch, surface band and boost timers before `Boarder_UpdateMotion` 0x11c770 (`AirMotion_Update`
    /// 0x108378, `GroundMotion_Update` 0x10a0d8, `RailSlideMotion_Update` 0x10b0d0, stationary 0x10afe0,
    /// `WipeoutMotion_Update` 0x10c2f0, `GetUpMotion_Update` 0x1102c8), applies the speed cap and speed sample, runs
    /// `Boarder_UpdateControl` 0x11c9a0, decays impacts/knocks and checks the world floor reset, runs `Score_Tick`
    /// 0x156e80, and aims the lean targets (`Boarder_UpdateLeanTargets` 0x129500).
    pub fn step(&mut self, world: &CollisionWorld, rails: &Rails, input: Input, dt: f32) {
        // `Boarder_PlaceAt`'s ray under the last placement: on a hit the rider stands at the hit point, and the board
        // and its normal (+0x2a0, +0x2c0) are tipped to the hit's normal (else the port's drop from 1 m, flat)
        if let Some((at, heading)) = self.place_ray.take() {
            if let Some((p, n)) = ground_tick::placement_ray(world, at) {
                self.pos = ground_tick::port_dir(p) * 0.01;
                self.up = ground_tick::placed_normal(Some(n));
                self.normal = ground_tick::port_dir(self.up);
                self.att = Some((orient::placed_attitude(heading, Some(n)), self.yaw));
                // a start's placement stands on the hit (motion 4 until pushed off on the ground)
                if self.place_start {
                    self.grounded = true;
                }
            } else if self.place_start {
                // STANDIN: no course collision under the start (a levels folder): the port's drop from 1 m, landing
                // on the port's own ground, for the game's rider left at the place
                self.place_start = false;
                self.pos += Vec3::Y * 1.0146;
                self.set_motion(1);
                self.set_control(control_tick::NATURAL_AIR);
            }
            if let Some(a) = self.anim.clone() {
                let pin = self.pose_update_in();
                a.update_pose(&pin);
            }
        }
        // Reconcile `motion` (+0x424) with any direct host/test mutation of `reset`, `crashed`, `rail`, `grounded`
        let resetting = self.reset.is_some();
        let expected_motion = if resetting || self.ctl == control_tick::SCRIPTED || self.in_gate() {
            4
        } else if self.sitting() {
            self.motion
        } else if self.crashed > 0.0 {
            if self.motion == 6 { 6 } else { 5 }
        } else if self.rail.is_some() {
            3
        } else if self.grounded {
            2
        } else {
            1
        };
        if self.motion != expected_motion {
            self.motion = expected_motion;
        }
        let mut ctl_input = input;
        if !resetting {
            self.trick_timer = (self.trick_timer - dt).max(0.0);
            self.hard_land = (self.hard_land - dt).max(0.0);
            if let Some((c, t)) = self.recover {
                self.recover = if t + dt < wipeout::clip_frames(c, self.stats.kind) / 30.0 { Some((c, t + dt)) } else { None };
            }
            if self.crashed <= 0.0 {
                self.shove = (self.shove - dt).max(0.0);
                if self.hard_land > 0.0 { ctl_input.jump = false; ctl_input.tuck = false; }
                self.input = ctl_input;
                self.boosting = false;
                self.rail_cooldown = (self.rail_cooldown - dt).max(0.0);
            }
        }
        // `cPreAI::vf1` 0x1146f8 -> `Boarder_FlushEndedClips` 0x117190 (`AnimCtl_FlushEndedClips` 0x15f700, row G5d2)
        if let Some(a) = &self.anim {
            a.flush_ended(&mut crate::rand::rand_game);
        }
        vf7::tick(self, world, rails, input, ctl_input, dt, resetting);
        // `cPostAI::vf1` 0x114780 -> `Boarder_UpdateAnimLayers` 0x117180 (`AnimCtl_UpdateLayers` 0x15f390 ->
        // `AnimCtl_BlendPose` 0x15f7c8) -> `Boarder_UpdatePose` 0x129628 -> `Boarder_UpdateSkeleton` 0x12ae18 ->
        // `CollBody_UpdateFromBones` 0x2361b0 (rows G5d2–G5d4).
        if let Some(a) = self.anim.clone() {
            let inp = self.anim_inputs();
            a.sync_rider(&inp);
            a.update_layers(dt * 60.0, &mut crate::rand::rand_game);
            let pin = self.pose_update_in();
            a.update_pose(&pin);
        }
        self.anim_tick = self.anim_tick.wrapping_add(1);
        // `cPlayer::vf7` 0x153390: after `cBoarder::vf7` 0x117198, update the player's vibration object
        // (`Rumble_Update` 0x150d18, row E10c3).
        if !self.ai {
            self.rumble_update();
        }
        if !resetting && self.reset.is_none() {
            self.boost_was = input.boost;
            if self.grounded && self.crashed <= 0.0 && self.vel.length() > 3.0 {
                self.safe_timer += dt;
                if self.safe_timer > 1.5 && !self.safe_external && self.surface != 0 {
                    self.safe = (self.pos, self.yaw);
                    self.safe_heading = None;
                    self.safe_timer = 0.0;
                }
            }
            // STANDIN (levels folder without course collision): nine seconds in the air or mesh reset triangles.
            // On a disc course (`world.course.is_some()`), out-of-bounds resets run through `Boarder_InstanceCollisions`
            // 0x125088 -> `Instance_OnPlayerContact` 0x13bd40 -> `TriggerScript_ExecOp` 0x13bfd0 op 13 (`0x13c3b4`:
            // `+0x304 = 1`, `Boarder_RequestReset`, row E1b2g7d3b4h2b), and the world-floor reset runs inside
            // `boarder_tick::boarder_tick`.
            if world.course.is_none()
                && ((!self.grounded && self.crashed <= 0.0 && self.rail.is_none() && self.air_time > 9.0)
                    || (self.rail.is_none() && world.in_reset(self.pos + Vec3::Y * 0.8, BODY_RADIUS)))
            {
                self.request_reset(Some(1));
            }
        }
    }

    /// `Boarder_UpdateMotion` 0x11c770: dispatches on `rider+0x424` (`self.motion`):
    /// 1 `AirMotion_Update` 0x108378, 2 `GroundMotion_Update` 0x10a0d8, 3 `RailSlideMotion_Update` 0x10b0d0,
    /// 4 stationary/reset (0x10afe0), 5 `WipeoutMotion_Update` 0x10c2f0, 6 `GetUpMotion_Update` 0x1102c8.
    pub(super) fn motion_update(&mut self, world: &CollisionWorld, rails: &Rails, dt: f32) {
        match self.motion {
            1 => self.air_motion_update(world, rails, dt),
            2 => {
                let lvl = if self.speed_timer > 0.0 { 1.0 } else { self.boost_lvl };
                self.boosting = 0.0 < lvl;
                if let Some(off) = self.ground_tick(world, dt, lvl) {
                    // off the snow (`Boarder_TakeOff` 0x128470 ran inside the tick, with `Jump_ApplyImpulse`):
                    // `AirMotion_Enter`, the chain `Jump_ApplyImpulse` starts (`Score_StartTrickChain` 0x1289d8), then
                    // out of the jump state 0xa `Takeoff_SetSpinRates` (state 0x10), out of any other `NATURAL_AIR` 0xd
                    let kind = (self.ctl == control_tick::NATURAL_AIR) as u32;
                    self.take_off();
                    self.begin_chain(0, off.steep);
                    self.air_enter(world, kind);
                    if off.jump {
                        // `set_control(SPIN)` invokes `spin_enter_game()` once with the fresh `takeoff_wind` & `land_normal`.
                        self.set_control(control_tick::SPIN);
                        // `Takeoff_SetSpinRates` clears the wind-ups once their rates are taken
                        self.rec.spin = [0.0; 3];
                        self.rec.flip = [0.0; 3];
                    } else {
                        self.set_control(control_tick::NATURAL_AIR);
                    }
                } else if self.grounded && self.crashed <= 0.0 && self.rail.is_none() {
                    // surface 6 (bounce / unskiable) and 10 (wall) put the rider down
                    match self.surface {
                        6 | 10 if self.tube_class == u8::MAX => { self.cause = "surface"; self.crash_kind = 0; self.wipe_out(); }
                        _ => {}
                    }
                }
            }
            3 => match &world.course {
                Some(course) if self.rail_grid => self.rail_motion_grid(world, course, dt),
                _ => self.rail_motion_poly(world, rails, dt),
            },
            4 => {}
            6 if self.sitting() => self.sit_getup_motion(world),
            5 | 6 => self.wipe_step(world, dt),
            _ => {}
        }
    }

    /// `AirMotion_Update` 0x108378: RK4 integration, `AirPredict_Tick` 0x123ec8, down ray & landing (row E8r),
    /// `Rail_TryCapture` (0x1089f0), and air walls (`Boarder_InstanceCollisions` 0x1089f8 + wall ray 0x108a2c).
    fn air_motion_update(&mut self, world: &CollisionWorld, rails: &Rails, dt: f32) {
        self.boost_lvl = 0.0;
        self.boosting = false;
        // Board frame (`rider+0x4aa0`, with position at pivot bone `frame_where`) as `Boarder_UpdatePose` left it
        // before RK4 moves `pos` (`AirMotion_Update` 0x108500).
        let bone = self.anim.as_ref().map_or([0.0, 0.0, 91.7 * self.stats.scale], |a| a.pivot_pos());
        let f0 = self.board_frame();
        let pre_frame = [
            f0[0],
            f0[1],
            f0[2],
            crate::pose::frame_where(f0, bone, false, 1, self.up, 0.0, self.stats.scale),
        ];
        let mut gp = ground_tick::to_game(self.pos, 100.0, 1.0);
        let mut gv = ground_tick::to_game(self.vel, 100.0, 0.0);
        crate::air::integrate_rk4(dt, &mut gp, &mut gv, false);
        let mut p = ground_tick::port_dir(gp) * 0.01;
        self.vel = ground_tick::port_dir(gv) * 0.01;
        self.air_time += dt;
        // `AirPredict_Tick` 0x123ec8 + predicted surface update (`AirMotion_Update` 0x1084a0..0x1084f8)
        self.predict.tick();
        if self.predict.t_land > 0.0 {
            self.land_time = self.predict.t;
        }
        let slope_kind = self.predict.word as i32;
        if slope_kind != -1 {
            if self.surface as i32 == slope_kind {
                if -1 < self.air_surface_ticks {
                    self.air_surface_ticks = 0;
                }
            } else {
                self.surface = (slope_kind as u32).min(19) as u8;
                self.air_surface_ticks = 0x8000_0001u32 as i32;
            }
        }
        // `AirMotion_Update` 0x108378 order (rows E8o, E8r): integration -> down ray & probe (landing) -> rail capture -> air walls
        let s = self.vel.length();
        {
            if world.course.is_some() {
                if let Some(hit) = self.course_landing(world, pre_frame, bone, &mut gp, gv) {
                    p = ground_tick::port_dir(gp) * 0.01;
                    self.pos = p;
                    self.height = hit.height_m;
                    self.grounded = true;
                    self.finish_course_landing(hit);
                    return;
                }
            } else if let Some(hit) = world.ground(p, 1.2, 0.02).filter(|h| self.vel.dot(h.normal) <= 0.5) {
                // STANDIN (levels folder without course collision): mesh ground fallback
                let vn = self.vel.dot(hit.normal);
                p.y = hit.y;
                let impact = vn;
                self.vel -= hit.normal * vn.min(0.0);
                let after = self.vel.length();
                if after > 0.5 { self.vel *= s.min(self.cap.max(SPEED_CAP)) / after; }
                self.normal = hit.normal;
                self.surface = hit.surface;
                self.height = 0.0;
                self.grounded = true;
                if self.air_time > 0.15 {
                    self.touch_down();
                    self.land_normal_ctl.crouch = (impact * 100.0 * -0.000_450_000_02).clamp(0.25, 1.0);
                    let tau = std::f32::consts::TAU;
                    let r = self.flip - tau * (self.flip / tau).round();
                    if r < -std::f32::consts::FRAC_PI_4 || impact < -27.77 { self.hard_land = 0.5; }
                }
                self.rumble_add(impact * 100.0 * f32::from_bits(0xba3c_be63));
                self.land_puffs_vn = Some(impact * 100.0);
                self.land(None);
                if self.crashed <= 0.0 {
                    self.set_motion(2);
                    let st = if self.hard_land > 0.0 {
                        control_tick::LAND_HARD
                    } else if self.air_time > 0.15 {
                        control_tick::LAND_NORMAL
                    } else {
                        control_tick::CRUISE
                    };
                    self.set_control(st);
                }
                self.steer = 0.0;
            }
        }
        self.pos = p;
        if self.grounded && self.crashed <= 0.0 && self.rail.is_none() {
            match self.surface {
                6 | 10 if self.tube_class == u8::MAX => { self.cause = "surface"; self.crash_kind = 0; self.wipe_out(); }
                _ => {}
            }
        }
        // `Rail_TryCapture` 0x125cb8 (call at 0x1089f0) before air walls (row E8o)
        let game_capture = match &world.course {
            Some(course) if !self.grounded && self.crashed <= 0.0 => {
                let f = self.board_bone_frame();
                let ci = ground_tick::CaptureIn { vel: ground_tick::to_game(self.vel, 100.0, 0.0), board_pos: f[3], frame: [f[0], f[1], f[2]], blend: self.rail_blend };
                let gated = self.capture_gated();
                let rw = course.rails.lock().unwrap_or_else(|e| e.into_inner());
                Some(ground_tick::rail_try_capture(&rw, &ci, &mut || if gated { 0xe } else { 0 }, &mut || false))
            }
            _ => None,
        };
        if let Some(Some(cap)) = game_capture {
            if let Some((ri, d, _)) = rails.nearest(self.pos, RAIL_REACH) {
                let (rp, tan) = rails.0[ri].at(d);
                self.vel = ground_tick::port_dir(cap.vel) * 0.01;
                let along = self.vel.dot(tan);
                let travel = tan * if along < 0.0 { -1.0 } else { 1.0 };
                let mut tw = f32::atan2(-travel.x, -travel.z) - self.facing();
                while tw > std::f32::consts::PI { tw -= std::f32::consts::TAU; }
                while tw < -std::f32::consts::PI { tw += std::f32::consts::TAU; }
                self.pos = rp;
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
        if game_capture.is_none() && !self.grounded && self.crashed <= 0.0 && self.rail_cooldown <= 0.0 && self.air_time > 0.08 && self.vel.y < 2.5 && !self.capture_gated() {
            if let Some((ri, d, _)) = rails.nearest(self.pos, RAIL_REACH) {
                let (rp, tan) = rails.0[ri].at(d);
                let along = self.vel.dot(tan);
                if along.abs() > 3.0 && along.abs() > 0.45 * s {
                    self.pos = rp;
                    let travel = tan * along.signum();
                    let mut tw = f32::atan2(-travel.x, -travel.z) - self.facing();
                    while tw > std::f32::consts::PI { tw -= std::f32::consts::TAU; }
                    while tw < -std::f32::consts::PI { tw += std::f32::consts::TAU; }
                    let along = along.signum() * s.min(along.abs().max(5.56));
                    self.rail = Some((ri, d, along));
                    self.set_motion(3);
                    self.rail_grid = false;
                    self.charge = 0.0;
                    let deg30 = 0.5235988;
                    self.rail_kind = if tw.abs() > 2.6179938 { 2 } else if tw < -deg30 { 4 } else if tw > deg30 { 3 } else { 1 };
                    self.rail_lean = 0.0;
                    self.land(Some(self.rail_kind));
                    self.set_control(control_tick::RAIL);
                    self.rail_twist = tw;
                    self.rail_goal = (tw / std::f32::consts::FRAC_PI_2).round() * std::f32::consts::FRAC_PI_2;
                    self.rail_goal0 = self.rail_goal;
                    self.rail_committed = self.rail_goal;
                    self.rail_held = true;
                    self.rail_side_signed = 0.0;
                    self.rail_entry = along.abs();
                    self.rail_spun = 0.0;
                    self.rail_side = 0.0;
                    self.rail_off = 0.0;
                    self.rail_time = 0.0;
                    self.rail_halves = 0;
                }
            }
        }
        // `Boarder_InstanceCollisions` 0x125088 (0x1089f8, row E8q) + wall ray (0x108a2c, row E8p), after rail capture.
        // `AirMotion_Update` 0x108378 runs the wall ray unconditionally after `Boarder_InstanceCollisions` using the
        // pre-RK4 board up (`rider+0x4ac0`, `pre_frame[2]`) and the translated collision body (`rider+0x470`, mask `0xcf`).
        if !self.grounded && self.crashed <= 0.0 {
            let body = world.course.as_ref().map(|course| ground_tick::air_instance_collisions(self, world, course));
            self.air_wall(world, body, pre_frame[1], pre_frame[2]);
        }
    }

    /// `Boarder_UpdateControl` 0x11c9a0: dispatches on `rider+0x428` (`self.ctl`):
    /// `3` cruise, `10` jump, `0xb` hard land, `0xc` normal land, `0xd` natural air, `0xe` prewind, `0xf` rail,
    /// `0x10` spin, `0x13` wipe-out, `0x14` get-up, `0x16` reset.
    pub(super) fn control_update(&mut self, world: &CollisionWorld, rails: &Rails, raw_input: Input, ctl_input: Input, dt: f32) {
        // Scripted scene control (`rider+0x428 == 1`, `cPreRaceHandler` / `cEndRaceHandler`): leave layer 0 and
        // `Boarder_UpdatePose`'s `skin_child = true` untouched while the scene plays.
        if self.ctl == control_tick::SCRIPTED {
            return;
        }
        // the start gate's states (8, 9, 7), until a reset takes the rider out of them
        if self.reset.is_none() && matches!(self.ctl, control_tick::GATE_ANTICIPATE | control_tick::GATE_LAUNCH | control_tick::GATE2BASE) {
            self.gate_control(&ctl_input);
            if let Some(flag) = self.reset_req.take() {
                self.request_reset(flag);
            }
            return;
        }
        // the start with no gate (0x11, 0x12), until a reset takes the rider out of them
        if self.reset.is_none() && matches!(self.ctl, control_tick::SIT_AND_WAIT | control_tick::GETUP_FROM_SIT) {
            self.sit_control();
            return;
        }
        // Reconcile `ctl` (+0x428) if a test/host mutated `reset`/`crashed`/`rail`/`grounded` directly
        if self.reset.is_some() {
            if self.ctl != control_tick::RESET {
                self.set_control(control_tick::RESET);
            }
        } else if self.crashed > 0.0 {
            if !matches!(self.ctl, control_tick::WIPEOUT | control_tick::GET_UP) {
                self.set_control(control_tick::WIPEOUT);
            }
        } else if self.rail.is_some() {
            if !matches!(self.ctl, control_tick::RAIL | control_tick::PREWIND | control_tick::JUMP) {
                self.set_control(control_tick::RAIL);
            }
        } else if self.grounded {
            if !matches!(self.ctl, control_tick::BUMP | control_tick::CRUISE | control_tick::PREWIND | control_tick::JUMP | control_tick::LAND_NORMAL | control_tick::LAND_HARD | control_tick::CHANGE_FAKIE | control_tick::FAKIE_CRUISE) {
                self.set_control(if ctl_input.jump { control_tick::PREWIND } else { control_tick::CRUISE });
            }
        } else if !matches!(self.ctl, control_tick::NATURAL_AIR | control_tick::SPIN) {
            self.set_control(control_tick::NATURAL_AIR);
        }

        match self.ctl {
            control_tick::RESET => self.reset_tick(dt),
            control_tick::WIPEOUT | control_tick::GET_UP => {
                self.wipeout_control(&raw_input);
                if let Some(flag) = self.reset_req.take() {
                    self.request_reset(flag);
                }
                self.input = Input::default();
            }
            control_tick::RAIL => self.rail_control_step(world, rails, &ctl_input, dt),
            control_tick::PREWIND | control_tick::JUMP if self.rail.is_some() => self.rail_control_step(world, rails, &ctl_input, dt),
            control_tick::BUMP | control_tick::CRUISE | control_tick::PREWIND | control_tick::JUMP | control_tick::LAND_NORMAL | control_tick::LAND_HARD | control_tick::CHANGE_FAKIE | control_tick::FAKIE_CRUISE => {
                let n = self.normal;
                let f = self.forward();
                let jump = self.ground_control(&ctl_input);
                if let Some(flag) = self.reset_req.take() {
                    self.request_reset(flag);
                    return;
                }
                if jump {
                    let c = self.jump_c;
                    let steep = self.apply_jump(c, n, f, self.board_up(), false);
                    self.jump_c = 0.0;
                    self.take_off();
                    self.begin_chain(0, steep);
                    self.air_enter(world, 0);
                    self.spin_enter_game();
                }
            }
            control_tick::NATURAL_AIR => {
                self.natural_air_control(&ctl_input);
                if let Some(flag) = self.reset_req.take() {
                    self.request_reset(flag);
                    return;
                }
            }
            control_tick::SPIN => {
                if self.spin_st.is_some() {
                    self.spin_tick(&ctl_input, dt);
                    if let Some(flag) = self.reset_req.take() {
                        self.request_reset(flag);
                        return;
                    }
                } else {
                    if ctl_input.reset {
                        self.request_reset(None);
                        return;
                    }
                    self.air_rotation(&ctl_input, dt);
                    self.air_grabs(&ctl_input, dt);
                    if self.spin != 0.0 || self.flip != 0.0 { self.att = None; }
                    let m = if self.data.goofy { -1.0 } else { 1.0 };
                    self.sc.update_spin((-(self.spin - self.spin_base) * m * 57.295776) as i32);
                    self.sc.update_flip(((self.flip - self.flip_base) * 57.295776) as i32);
                }
            }
            _ => {}
        }
    }

    /// Spin and flip in the air, as `SpinState_Update` 0x100908 does it. Holding the stick drives the
    /// rotation inside a band that narrows through the jump; letting go finishes it: forwards to
    /// the next half turn (spin) or full turn (flip), back only when within 40 degrees.
    pub fn air_rotation(&mut self, input: &Input, dt: f32) {
        use std::f32::consts::{PI, TAU};
        let dir_s = if input.steer > 0.5 { 1.0 } else if input.steer < -0.5 { -1.0 } else { 0.0 };
        let dir_f = if input.flip > 0.5 { 1.0 } else if input.flip < -0.5 { -1.0 } else { 0.0 };
        let k = self.stats.spin_scale();
        let shrink = (0.99301 + 0.00201 * self.stats.tricks).powf(dt * 60.0);
        if !self.air_mode2 && dir_s == 0.0 && dir_f == 0.0 && self.air_time > dt * 1.5 {
            // first moment with the stick let go: from now on the rotation completes itself
            self.air_mode2 = true;
            for ax in [&mut self.spin_ax, &mut self.flip_ax] { ax.let_go(); }
        }
        if self.air_mode2 && self.grab == 0 && self.uber == 0.0 && (dir_s != 0.0 || dir_f != 0.0) && self.spin_ax.w.abs() < 0.7 && self.flip_ax.w.abs() < 0.7 {
            // SpinState_StartFromStick: a fresh press once everything has settled starts a new
            // (unwound) rotation; what was done so far is banked and the rest is a "Late" trick
            let w0 = 5.2531 * k;
            self.spin_ax = Axis::start(dir_s * w0);
            self.flip_ax = Axis::start(dir_f * w0);
            self.air_mode2 = false;
            self.bank_late();
        }
        let gain = 2.509 * k;
        let mode2 = self.air_mode2;
        let spin_err = |a: f32, w_dir: f32| {
            let e = (a + PI).rem_euclid(TAU) - PI;
            if e.abs() < 40f32.to_radians() { -e }
            else if e.abs() > 140f32.to_radians() { PI * e.signum() - e }
            else { let next = if w_dir >= 0.0 { (a / PI).ceil() * PI } else { (a / PI).floor() * PI }; next - a }
        };
        let flip_err = |a: f32, w_dir: f32| {
            let e = (a + PI).rem_euclid(TAU) - PI;
            if e.abs() < 40f32.to_radians() { -e }
            else { let next = if w_dir >= 0.0 { (a / TAU).ceil() * TAU } else { (a / TAU).floor() * TAU }; next - a }
        };
        let spin = self.spin;
        let flip = self.flip;
        let ds = self.spin_ax.step(dir_s, mode2, gain, shrink, dt, |w| spin_err(spin, w));
        let df = self.flip_ax.step(dir_f, mode2, gain, shrink, dt, |w| flip_err(flip, w));
        self.spin += ds;
        self.yaw -= ds;
        self.flip += df;
        self.flip_dir = if self.flip_ax.w.abs() > 0.05 { self.flip_ax.w.signum() } else { 0.0 };
    }

    /// Grabs, tweaks and uber tricks while in the air. The scoring is the game's (`SpinState_UpdateTrickClips`
    /// 0x1272e8): `Score_StartGrab` as a grab reaches its hold, the hold scored by `Score_Tick`, and
    /// `Scoring_OnTrickEvent` as it is let go (an uber's with its length in seconds).
    pub fn air_grabs(&mut self, input: &Input, dt: f32) {
        if self.air_time < 0.15 { return; }
        if self.uber > 0.0 {
            // an uber trick plays right through; it pays at marker 1 (`SpinState_UpdateTrickClips` 0x1272e8) and
            // clears its landing/rail gate strictly past marker 4 (`AnimClip_Advance` 0x15a030)
            let cm = self.active_uber_markers();
            let frames = (cm.frames as f32).max(1.0);
            self.uber += dt * 30.0;
            self.grab = 0;
            if !self.uber_scored && cm.is_past(1, self.uber) {
                self.uber_scored = true;
                self.ubers_done += 1;
                let clip = self.uber_clip();
                self.sc.end_grab(frames / 30.0, clip);
                self.grab_scored = false;
            }
            if self.uber >= frames - 1.0 {
                self.uber = 0.0;
                self.uber_scored = false;
            }
        } else if let Some(i) = COMBOS.iter().position(|c| *c == input.grab & 15) {
            let rate = 30.0 * (0.78212035 + 0.8057834 * self.stats.tricks);
            if self.grab != i as u8 + 1 {
                self.release_grab();
                self.grab = i as u8 + 1;
                self.grab_hold = 0.0;
                self.grab_out = None;
            }
            let row = &self.data.rows[i];
            let cm = self.grab_row_markers(i, false);
            let m1 = cm.marker(1).unwrap_or(10.0);
            let m2 = cm.marker(2).unwrap_or(17.0);
            // the grab clip reaches in and holds at its second marker (grab clips play at
            // 0.782 + 0.806 x tricks of normal speed, Grab_Update); the grab counts from marker 1
            self.grab_hold = (self.grab_hold + rate * dt).min(m2);
            if self.grab_hold >= m1 {
                if !self.grab_scored {
                    self.grab_scored = true;
                    self.grab_tw = false;
                    self.grab_done[i] = true;
                    self.sc.start_grab(grab_clip(row.grab));
                }
                // the signature uber (bxUT_SIG...) starts from the grab the trick book gives it
                let sig = crate::trickdata::signature_grab(self.data.name) == Some(row.grab);
                // each board type has its own set (bxUT_, frUT_, exUT_ + style + grab): match on the grab
                let uber = self.ubers.iter().position(|u| (!row.uber_clip.is_empty() && uber_grab(&u.0) == uber_grab(row.uber_clip) && !u.0.contains("UT_SIG")) || (sig && u.0.contains("UT_SIG")));
                if input.tweak && self.uber_ready() && self.uber == 0.0 && uber.is_some() {
                    self.uber = 0.01;
                    self.uber_scored = false;
                    self.uber_id = uber.unwrap();
                    // STANDIN: the uber clip replaces the grab, so its hold starts over at the uber's rate
                    let clip = self.uber_clip();
                    self.sc.start_grab(clip);
                } else if input.tweak && !self.grab_tw {
                    // STANDIN: a tweak keeps the grab going at the tweak clip's rate and takes its name
                    self.grab_tw = true;
                    self.grab_tweaked[i] = true;
                    if let Some(r) = crate::score::grab_rate(grab_clip(row.tweak)) { self.sc.grab_rate = r; }
                }
            }
        } else {
            // let go: the clip plays out from where it was; landing before it is past its
            // fourth marker is a crash
            if self.grab != 0 { self.grab_out = Some((self.grab, self.grab_hold)); }
            self.release_grab();
            self.grab = 0;
            self.grab_hold = 0.0;
            if let Some((g, f)) = self.grab_out {
                let rate = 30.0 * (0.78212035 + 0.8057834 * self.stats.tricks);
                let n = self.grab_row_markers((g as usize - 1).min(14), self.grab_tw).frames as f32;
                self.grab_out = if f + rate * dt >= n - 1.0 { None } else { Some((g, f + rate * dt)) };
            }
        }
    }
    /// The held grab let go (`Scoring_OnTrickEvent`(0, its clip)): into the jump's grab list.
    pub fn release_grab(&mut self) {
        if !self.grab_scored { return; }
        self.grab_scored = false;
        if self.grab == 0 { return; }
        let row = &self.data.rows[(self.grab as usize - 1).min(14)];
        let clip = grab_clip(if self.grab_tw { row.tweak } else { row.grab });
        self.sc.end_grab(0.0, clip);
    }
    /// The uber being done as the game's clip id (through its name in the trick-name table).
    fn uber_clip(&self) -> u32 {
        let clip = self.ubers.get(self.uber_id).map(|u| u.0.clone()).unwrap_or_default();
        let sig = crate::trickdata::signature_grab(self.data.name);
        let row = self.data.rows.iter().find(|r| (!r.uber_clip.is_empty() && !clip.contains("UT_SIG") && uber_grab(r.uber_clip) == uber_grab(&clip)) || (clip.contains("UT_SIG") && Some(r.grab) == sig));
        row.map_or(0, |r| grab_clip(crate::trickdata::uber_name(self.data.name, r.grab).unwrap_or(r.uber)))
    }
    /// The clip-type gate of `Rail_TryCapture` 0x125cb8 (row E8n): no capture while the layer-0 clip is of type 0xe, 0xf or
    /// 0x10 (descriptor table 0x325fa8: clip ids 0x278..=0x291, 0x292..=0x2ab and 0x2ac..=0x2db, the grab, tweak and uber
    /// clips) and clip flag 4 (`AnimCtl_TestClipFlag`, set by `AnimClip_Advance` 0x15a030 once the clip's time is past its
    /// fourth marker, row E8s) is not set. The port keeps no clip ids in the air, so this is its form of that test: the same one it makes for `Landing_CheckAngles` 0x12ba78 in [`Rider::land`]
    /// (a grab held or still playing out short of its fourth marker, an uber trick not yet done). The fall-recover clip
    /// 0x224 and the spin and flip clips are not in those ranges (0x224 is type 0): they never gate.
    /// The board's frame (rider+0x4aa0..: its x, y and z rows and the position it is drawn at) as `Boarder_UpdatePose`
    /// builds it ([`crate::pose::board_frame`]) from the kept attitude (or the one placed from the yaw), the steer, the
    /// rider's up and body height, the lean, and the trick's spin and flip about the pivot bone's height (`pivot_z`,
    /// from `AnimHost::pivot_pos()` when loaded). STANDIN: the board's side on the ground (+0x330) is the attitude's.
    pub fn board_frame(&self) -> [[f32; 4]; 4] {
        let o = match &self.att {
            Some((o, _)) => *o,
            None => orient::placed_attitude(placed_heading(self.yaw), None),
        };
        let motion = if self.crashed > 0.0 { 5 } else if self.rail.is_some() { 3 } else if self.grounded { 2 } else { 1 };
        let pivot_z = match &self.anim {
            Some(a) => a.pivot_pos()[2],
            None => 91.7 * self.stats.scale,
        };
        crate::pose::board_frame(&crate::pose::PoseIn {
            quat: o.q,
            // rider+0x214 in the game's sign (the port's steer is the other way: `port_from_records`)
            steer: -self.steer,
            motion,
            class: self.stats.kind as u32,
            pos: ground_tick::to_game(self.pos, 100.0, 1.0),
            up: self.up,
            height: self.body_height,
            side: self.wipe.as_ref().map_or(o.side, |w| w.probe_side()),
            lean: self.lean[0],
            lean_scale: self.stats.scale,
            spin: self.spin,
            flip: self.flip,
            pivot_z,
        })
    }
    /// The take-off into the spin state as the game makes it (row G1a5b3b1): `Takeoff_SetSpinRates` 0x126e30
    /// ([`crate::jump::takeoff_spin_rates`]) from the wind-ups and the tricks stat, then `SpinControl_Enter` 0x100598
    /// ([`crate::spin::spin_enter`]): the rates scaled, the bands, and the turn toward the predicted landing's slope
    /// ([`crate::spin::landing_align`]) on the kept attitude. STANDIN: no take-off clip (the spin from the wind-ups
    /// always, and the launch clip's type 0xb when it spins or flips, row G5), the wind-ups the port's own prewind's
    /// (`wind`, `wind_flip`)
    fn spin_enter_game(&mut self) {
        let o = match &self.att {
            Some((o, _)) => *o,
            None => orient::placed_attitude(placed_heading(self.yaw), None),
        };
        let layer0_clip = self.anim.as_ref().map_or(0, |a| a.clip(0) as i64);
        let t = crate::jump::takeoff_spin_rates(&crate::jump::TakeoffState {
            clip: layer0_clip,
            x208: self.crouch_v,
            tricks_stat: self.stats.bytes[12],
            wind_spin: self.takeoff_wind.0,
            wind_flip: self.takeoff_wind.1,
            class: self.stats.kind as u32,
            // `Takeoff_SetSpinRates` 0x126e30 reads the stance word itself (0x126f5c)
            fakie: self.stance() != 0,
        });
        if let Some(v) = t.x1f0 {
            self.vf7.eases[0] = [v, 0.0, v];
        }
        let mut st = crate::spin::SpinObj { w_spin: t.spin, w_flip: t.flip, ..Default::default() };
        let mut e = crate::spin::SpinEnterRider {
            x138: if self.spin_used { 1.0 } else { 0.0 },
            switch: (self.switch != self.data.goofy) as u32,
            stance: self.data.goofy as u32,
            kind: self.rail_kind,
            up_z: o.up[2],
            wind_spin: self.vf7.x274,
            wind_flip: self.vf7.x278,
            x218: self.rec.steer[1],
            x21c: self.rec.steer[2],
            x268: self.vf7.eases[4],
        };
        let a = crate::spin::AlignRider { slope_kind: self.land_word, slope: self.land_normal, fwd: o.fwd, quat: o.q, class: self.stats.kind as u32 };
        let clip_type = if let Some(anim) = &self.anim {
            anim.reset_trick_clips();
            if t.launch_clip {
                anim.play_launch_clip(&mut crate::rand::rand_game);
            } else {
                anim.play_takeoff_clip(if self.rail.is_some() { self.rail_kind } else { 0 }, &mut crate::rand::rand_game);
            }
            anim.clip_type(0)
        } else if t.launch_clip && (t.spin != 0.0 || t.flip != 0.0) {
            // STANDIN (without AnimHost): launch clip taken as type 0xb when spinning or flipping
            0xb
        } else {
            0
        };
        crate::spin::spin_enter(&mut st, &mut e, &a, clip_type);
        self.vf7.x274 = e.wind_spin;
        self.vf7.x278 = e.wind_flip;
        self.rec.steer[1] = e.x218;
        self.rec.steer[2] = e.x21c;
        self.vf7.eases[4] = e.x268;
        self.spin_st = Some(st);
        self.att = Some((o, self.yaw));
    }

    /// Fold any active `spin` / `flip` into `self.att` via `SpinControl_Exit` 0x1029d0 (`crate::spin::spin_exit`),
    /// preserving the pivot bone's world position, and clear `spin_st`, `spin`, `flip`.
    fn fold_spin_into_att(&mut self) {
        let had = self.spin_st.take().is_some();
        if !had && self.spin == 0.0 && self.flip == 0.0 {
            return;
        }
        let Some((o, y)) = self.att else { return };
        let bone = match &self.anim {
            Some(a) => a.pivot_pos(),
            None => [0.0, 0.0, 91.7 * self.stats.scale],
        };
        let mut r = crate::spin::SpinRider {
            quat: o.q,
            spin: self.spin,
            flip: self.flip,
            pos: ground_tick::to_game(self.pos, 100.0, 1.0),
            bone,
            ..Default::default()
        };
        if let Some(o2) = crate::spin::spin_exit(&mut r) {
            self.att = Some((o2, y));
            self.pos = ground_tick::port_dir(r.pos) * 0.01;
        }
        self.spin = 0.0;
        self.flip = 0.0;
    }

    /// The spin state ended (`SpinControl_Exit` 0x1029d0, [`crate::spin::spin_exit`]): any spin or flip left turned
    /// into the kept attitude, the position moved so the pivot bone stays put
    fn end_spin(&mut self) {
        if self.spin_st.is_none() {
            return;
        }
        self.fold_spin_into_att();
    }

    /// Feeds the host's `Ps2Pad::play` device state and parsed disc `BTNMAP<n>.DAT` config directly into the rider
    /// (`cInput` + `Pad_SetupVibration` 0x152770, row E10c3).
    pub fn set_host_pad(&mut self, dev: crate::controls::PadDevice, cfg: Option<crate::input::PadConfig>) {
        self.pad_dev = dev;
        self.pad_from_host = true;
        self.pad_cfg = cfg;
    }

    /// `cPlayer::vf12` 0x153350 -> `Rumble_Add` 0x150be8 (`control::Rumble::add` -> `cPS2Device::vf3` 0x17b590).
    pub fn rumble_add(&mut self, amount: f32) {
        if self.ai {
            return;
        }
        struct Env<'a> { muted: bool, pad: &'a mut crate::input::Rumble }
        impl crate::control::RumbleEnv for Env<'_> {
            fn held_off(&mut self) -> bool { self.muted }
            fn pulse(&mut self, frames: i32) { self.pad.set_small(1, frames); }
            fn motor(&mut self, strength: f32, mode: i64) { self.pad.set_large(strength, mode as i32); }
        }
        let mut env = Env { muted: self.rumble_muted, pad: &mut self.pad_rumble };
        self.vibration.add(&mut env, amount);
    }

    /// `cPlayer::vf11` 0x1532c0 -> `Rumble_Impact` 0x150a80 (`impact::rumble_impact` -> `cPS2Device::vf3` 0x17b590).
    pub fn rumble_impact(&mut self, vel_game: [f32; 4], normal_game: [f32; 4]) {
        if self.ai {
            return;
        }
        let mode = if self.rumble_muted { Some(1) } else { None };
        if crate::impact::player_rumbles(mode) {
            if let Some(frames) = crate::impact::rumble_impact(&mut self.vibration.level, vel_game, normal_game, mode) {
                self.pad_rumble.set_small(1, frames);
            }
        }
    }

    /// `cPlayer::vf7` 0x153390 -> `Rumble_Update` 0x150d18 (`control::Rumble::update` -> `cPS2Device::vf4` 0x17b5b0).
    pub fn rumble_update(&mut self) {
        if self.ai {
            return;
        }
        struct Env<'a> { muted: bool, pad: &'a mut crate::input::Rumble }
        impl crate::control::RumbleEnv for Env<'_> {
            fn held_off(&mut self) -> bool { self.muted }
            fn pulse(&mut self, frames: i32) { self.pad.set_small(1, frames); }
            fn motor(&mut self, strength: f32, mode: i64) { self.pad.set_large(strength, mode as i32); }
        }
        let mut env = Env { muted: self.rumble_muted, pad: &mut self.pad_rumble };
        self.vibration.update(&mut env);
    }

    /// The pad as the game reads it this tick: when [`Rider::pad_from_host`] is set (row E10c3), `self.pad_dev` was
    /// already updated by `Ps2Pad::play` (`inputring`) and is used directly; otherwise (AI riders, `TRICKY_AUTOPLAY`,
    /// or unit tests calling `Rider::step` directly), synthesizes a libpad word + sticks from the port's `Input`.
    fn read_pad(&mut self, input: &Input) {
        if self.pad_from_host {
            return;
        }
        let byte = |v: f32| ((v.clamp(-1.0, 1.0) * 127.5) + 127.5).round().clamp(0.0, 255.0) as u8;
        // (the word as libpad hands it over, its bytes swapped: up 0x1000, down 0x4000, right 0x2000, left 0x8000,
        // square 0x80, cross 0x40; `controls::PS2_BITS`)
        let mut ps2 = 0u16;
        if input.jump { ps2 |= 0x40; }
        if input.boost || input.tweak { ps2 |= 0x80; }
        // select: the reset (`BTNMAP` action 0x25)
        if input.reset { ps2 |= 0x100; }
        // the shoulder buttons (L1 0x4, R1 0x8, L2 0x1, R2 0x2): the grab combos
        for (bit, m) in [(1, 0x4), (2, 0x8), (4, 0x1), (8, 0x2)] {
            if input.grab & bit != 0 { ps2 |= m; }
        }
        // (on the snow a computer rider's wind-up stick is the d-pad's x while it crouches for a jump: map 0's
        // prewind spin; the tuck and brake keys the left stick up and down: map 0's crouch and brake, row G1i1)
        let dx = match input.wind { Some(w) if self.grounded && input.jump => w, _ => input.steer };
        if 0.5 < dx { ps2 |= 0x2000; }
        if dx < -0.5 { ps2 |= 0x8000; }
        if 0.5 < input.flip { ps2 |= 0x1000; }
        if input.flip < -0.5 { ps2 |= 0x4000; }
        let ly = if !self.grounded && input.flip != 0.0 { byte(-input.flip) } else if input.tuck { 0 } else if input.brake { 255 } else { 128 };
        self.pad_dev.read(ps2, Some([byte(input.steer), ly, 128, 128]));
    }

    /// The 15 grab trick slots (`TRICK_SLOTS[ch][board_class][k][0]`, 0x333098) for this rider.
    pub fn trick_slots(&self) -> [u16; 15] {
        let ch = RIDERS.iter().position(|r| r.name == self.data.name).unwrap_or(0);
        let rows = &tricky_data::trick_slots::TRICK_SLOTS[ch][(self.stats.kind as usize).min(2)];
        std::array::from_fn(|k| rows[k][0])
    }

    /// The rider's button map as `Pad_SetupVibration` 0x152770 binds it (rows G1a5b3b2b, E10c3, C11e): when
    /// `self.pad_cfg` was parsed from the disc's `DATA/CONFIG/BTNMAP<n>.DAT` (`input::parse_button_map`), binds it
    /// via `input::bind` (including `cInput +0x1cc` `shown` buttons) with the 15 grab combos bound to column 0 of
    /// `TRICK_SLOTS[ch][kind]` (0x333098); falls back to `ButtonMap::btnmap(0, slots)` only when running without the
    /// disc. When `self.pad_tables` is set (`Pad_SetConfig` 0x17a2f8, e.g. `LessonPads::swap` during a tutorial
    /// preview), applies those tables over the bound map.
    pub fn button_map(&self) -> crate::controls::ButtonMap {
        let slots = self.trick_slots();
        let mut map = match &self.pad_cfg {
            Some(cfg) => crate::input::bind(cfg, slots),
            None => crate::controls::ButtonMap::btnmap(0, slots),
        };
        if let Some(tables) = &self.pad_tables {
            crate::input::set_config(&mut map, tables);
        }
        map
    }

    /// An air tick of the spin state on the game's code (row G1a5b3b1): the pad word `cPlayer::GetControls` makes
    /// for state 0x10 ([`crate::controls::get_controls`]), then `SpinState_Update` 0x100908
    /// ([`crate::spin::spin_update`]) on the kept attitude and the spin and flip so far: the turn toward the landing,
    /// the stick-driven rates in their bands, the auto-complete, the scored degrees. STANDIN: the animation's answers
    /// (no clip, type 0, phase 0), no half-pipe, the pivot bone at the hips' height (91.7 cm), the clips and lean it
    /// asks for not played (row G5)
    fn spin_tick(&mut self, input: &Input, dt: f32) {
        let Some(mut st) = self.spin_st else { return };
        self.read_pad(input);
        let map = self.button_map();
        let mut trick = 0x1a;
        let mut slope = false;
        let word = crate::controls::get_controls(
            crate::controls::ControlsIn { state: 0x10, paused: false },
            &mut crate::controls::Mapper { map: &map, pad: &self.pad_dev },
            &mut trick,
            &mut || 0,
            &mut slope,
        );
        let o = match &self.att {
            Some((o, _)) => *o,
            None => orient::placed_attitude(placed_heading(self.yaw), None),
        };
        let bone = self.anim.as_ref().map_or([0.0, 0.0, 91.7 * self.stats.scale], |a| a.pivot_pos());
        let pos_before = ground_tick::to_game(self.pos, 100.0, 1.0);
        let switch_before = (self.switch != self.data.goofy) as u32;
        let mut r = crate::spin::SpinRider {
            timescale: dt * 60.0,
            land: (self.land_time - self.air_time).max(0.0),
            quat: o.q,
            spin: self.spin,
            flip: self.flip,
            tricks: self.stats.bytes[12],
            stat10: self.stats.bytes[2],
            mirror: self.data.goofy as u32,
            switch: switch_before,
            wind_spin: self.vf7.x274,
            wind_flip: self.vf7.x278,
            x1f0: self.vf7.eases[0][0],
            x1f4: self.vf7.eases[0][1],
            x1f8: self.vf7.eases[0][2],
            class: self.stats.kind as u32,
            vel: ground_tick::to_game(self.vel, 100.0, 0.0),
            pos: pos_before,
            bone,
            x5800: self.land_vel[2],
            ..Default::default()
        };
        let before = self.spin;
        // `SpinState_UpdateTrickClips` 0x1272e8: run directly on live `AnimHost` when attached (row G5d2),
        // falling back to `Rider::trick_ctl` when running without disc `.afl`s.
        let (tc, anim) = if let Some(a) = self.anim.clone() {
            let (clip_before, type_before) = (a.clip(0), a.clip_type(0));
            let tc = if st.owed == 0.0 {
                let (ans, tcalls) = a.update_trick_clips(
                    (word >> 9) & 1,
                    word & 0xff,
                    self.uber_timer,
                    self.vel.y * 100.0,
                    &mut crate::rand::rand_game,
                );
                let ch = RIDERS.iter().position(|r| r.name == self.data.name).unwrap_or(0);
                let rows = &tricky_data::trick_slots::TRICK_SLOTS[ch][(self.stats.kind as usize).min(2)];
                for c in tcalls {
                    match c {
                        crate::animhost::TrickClipCall::StartGrab(clip) => {
                            self.sc.start_grab(clip);
                            if let Some(i) = rows.iter().position(|r| r[1] as u32 == clip) {
                                self.grab_done[i] = true;
                            }
                        }
                        crate::animhost::TrickClipCall::TrickEvent { clip, duration } => {
                            self.sc.end_grab(duration, clip);
                            if (0x2ac..=0x2db).contains(&clip) {
                                self.ubers_done = self.ubers_done.saturating_add(1);
                            }
                        }
                        crate::animhost::TrickClipCall::SetTrickClipRate(clip) => {
                            if let Some(rate) = crate::score::grab_rate(clip) {
                                self.sc.grab_rate = rate;
                            }
                            if let Some(i) = rows.iter().position(|r| r[2] as u32 == clip) {
                                self.grab_tweaked[i] = true;
                            }
                        }
                    }
                }
                ans
            } else {
                0
            };
            let (clip_after, type_after) = (a.clip(0), a.clip_type(0));
            let start = crate::jump::spin_start_from_stick(word, self.stats.bytes[12], self.switch != self.data.goofy);
            let anim = crate::spin::Anim {
                clip: clip_before,
                clip_type: type_before,
                phase: a.layer_phase(0),
                trick_clips: tc,
                start_from_stick: start.is_some() as u32,
                trick_clip: (clip_after != clip_before || type_after != type_before).then_some((clip_after, type_after)),
                ..Default::default()
            };
            (start, anim)
        } else {
            self.trick_ctl.advance(dt);
            let tc = if st.owed == 0.0 {
                self.trick_clips_step((word >> 9) & 1, word & 0xff)
            } else {
                0
            };
            let start = crate::jump::spin_start_from_stick(word, self.stats.bytes[12], self.switch != self.data.goofy);
            let anim = crate::spin::Anim {
                clip: if self.trick_ctl.clip == 0x300 { 0 } else { self.trick_ctl.clip },
                clip_type: if self.trick_ctl.clip == 0x300 { 0 } else { self.trick_ctl.clip_type },
                trick_clips: tc,
                start_from_stick: start.is_some() as u32,
                ..Default::default()
            };
            (start, anim)
        };
        let start = tc;
        let calls = crate::spin::spin_update(word, &mut st, &mut r, &anim);
        let started = start.filter(|_| calls.contains(&crate::spin::SpinCall::StartFromStick));
        for c in calls {
            match c {
                crate::spin::SpinCall::ScoreSpin(d) => self.sc.update_spin(d),
                crate::spin::SpinCall::ScoreFlip(d) => self.sc.update_flip(d),
                crate::spin::SpinCall::PlayClip(clip) => {
                    if let Some(a) = &self.anim {
                        a.play_clip(clip, 0, 5, &mut crate::rand::rand_game);
                    }
                }
                crate::spin::SpinCall::TurnLayers(bits) => {
                    if let Some(a) = &self.anim {
                        a.turn_all_layers(f32::from_bits(bits));
                    }
                }
                crate::spin::SpinCall::ExitClip => {
                    if let Some(a) = &self.anim {
                        a.play_exit_clip(&mut crate::rand::rand_game);
                    }
                }
                crate::spin::SpinCall::Lean(x, y) => {
                    if let Some(a) = &self.anim {
                        a.update_lean_anim(f32::from_bits(x), f32::from_bits(y), self.stance(), &mut crate::rand::rand_game);
                    }
                }
                crate::spin::SpinCall::LandingAlign => {
                    let mut o2 = o;
                    o2.q = r.quat;
                    orient::update_orientation(&mut o2);
                    let a = crate::spin::AlignRider {
                        slope_kind: self.land_word,
                        slope: self.land_normal,
                        fwd: o2.fwd,
                        quat: o2.q,
                        class: self.stats.kind as u32,
                    };
                    let mut axis = [st.align_axis[0], st.align_axis[1], st.align_axis[2], st.align_w];
                    let mut ang = st.align;
                    crate::spin::landing_align(&a, &mut axis, &mut ang);
                    st.align = ang;
                    st.align_axis = [axis[0], axis[1], axis[2]];
                    st.align_w = axis[3];
                }
                // the reset button (pad bit 8): `Boarder_RequestReset`, no store of +0x304
                crate::spin::SpinCall::Reset(_) => self.reset_req = Some(None),
                _ => {}
            }
        }
        self.vf7.x274 = r.wind_spin;
        self.vf7.x278 = r.wind_flip;
        self.vf7.eases[0] = [r.x1f0, r.x1f4, r.x1f8];
        if r.pos != pos_before {
            self.pos = ground_tick::port_dir(r.pos) * 0.01;
        }
        if r.switch != switch_before {
            self.switch = (r.switch != 0) != self.data.goofy;
            if let Some(a) = &self.anim {
                a.set_stance(r.x46d4);
                a.set_facing(r.x46e0);
            }
        }
        self.spin = r.spin;
        self.flip = r.flip;
        self.yaw -= self.spin - before;
        self.flip_dir = if st.w_flip.abs() > 0.05 { st.w_flip.signum() } else { 0.0 };
        if r.quat != o.q || self.spin != before {
            let mut o2 = o;
            o2.q = r.quat;
            if r.quat != o.q {
                orient::update_orientation(&mut o2);
            }
            self.att = Some((o2, self.yaw));
        }
        self.spin_st = Some(st);
        // (the AI driver plans with the port's axes: theirs mirror the spin object's rates and bands)
        (self.spin_ax.w, self.spin_ax.hi, self.spin_ax.lo, self.spin_ax.floor) = (st.w_spin, st.spin_hi, st.spin_lo, st.spin_floor);
        (self.flip_ax.w, self.flip_ax.hi, self.flip_ax.lo, self.flip_ax.floor) = (st.w_flip, st.flip_hi, st.flip_lo, st.flip_floor);
        self.air_mode2 = st.mode == 2;
        if let Some(s) = started {
            self.late_start(s);
        }
    }

    /// A late trick started from the stick (row G1a5b3b2), as `SpinState_StartFromStick` 0x102158 finishes it: the
    /// rates written (+0x2c, +0x30) and the object's +0x58 set, the trick so far scored and the meter given
    /// (`Score_CommitAndRestartChain` 0x156568, `Boarder_AddMeter`: [`Rider::bank_late`]), then state 1 and 0x10
    /// again: `SpinControl_Exit` (the spin and flip so far into the attitude) and `SpinControl_Enter` on the new
    /// rates. STANDIN: its clip (0x226..0x22d by the direction) not played, taken as of type 0xb (row G5)
    fn late_start(&mut self, s: crate::jump::SpinStart) {
        let Some(mut st) = self.spin_st else { return };
        st.w_spin = s.spin;
        st.w_flip = s.flip;
        st.x58 = 1;
        self.bank_late();
        self.end_spin();
        self.spin = 0.0;
        self.flip = 0.0;
        let o = match &self.att {
            Some((o, _)) => *o,
            None => orient::placed_attitude(placed_heading(self.yaw), None),
        };
        let mut e = crate::spin::SpinEnterRider {
            x138: if self.spin_used { 1.0 } else { 0.0 },
            switch: (self.switch != self.data.goofy) as u32,
            stance: self.data.goofy as u32,
            kind: self.rail_kind,
            up_z: o.up[2],
            wind_spin: self.vf7.x274,
            wind_flip: self.vf7.x278,
            x218: self.rec.steer[1],
            x21c: self.rec.steer[2],
            x268: self.vf7.eases[4],
        };
        let a = crate::spin::AlignRider { slope_kind: self.land_word, slope: self.land_normal, fwd: o.fwd, quat: o.q, class: self.stats.kind as u32 };
        let clip_type = if let Some(anim) = &self.anim {
            if let Some(c) = s.clip {
                anim.play_clip(c, 0, 5, &mut crate::rand::rand_game);
            }
            anim.clip_type(0)
        } else {
            0xb
        };
        crate::spin::spin_enter(&mut st, &mut e, &a, clip_type);
        self.vf7.x274 = e.wind_spin;
        self.vf7.x278 = e.wind_flip;
        self.rec.steer[1] = e.x218;
        self.rec.steer[2] = e.x21c;
        self.vf7.eases[4] = e.x268;
        self.spin_st = Some(st);
    }

    /// `AirMotion_Update` 0x108378 (`0x108a00..0x108e50`, rows G20c3c3 & E8p): sets collision body mask
    /// `rider+0x494 = 0xcf`, casts `cWorldBoarder(rider+0x470, 0)` through `World_RayCast` 0x25aff8 on the course
    /// (or `CollisionWorld::air_wall_cast` on a levels folder without course collision), hands any hit (`0 < frac`)
    /// to [`Self::air_wall_hit_up`] with the pre-RK4 board up (`rider+0x4ac0`), and leaves the live body's mask at `-1`.
    fn air_wall(&mut self, world: &CollisionWorld, body: Option<crate::collbody::CollBody>, fwd: [f32; 4], up: [f32; 4]) {
        let mut body = body.or_else(|| self.anim.as_ref().and_then(|a| a.pose_snapshot()).map(|s| s.coll_body)).unwrap_or_else(|| {
            let f0 = self.board_frame();
            ground_tick::bind_body_at(f0[3], fwd, up, self.stats.scale)
        });
        body.x24 = 0xcf;
        let hit = match &world.course {
            Some(course) => {
                let mut q = crate::worldboarder::WorldBoarder::new(&body, 0);
                let (t, h) = course.ray_cast(&mut q, world.showoff, None, &|i| world.course_skips(i));
                h.filter(|_| 0.0 < t).map(|h| crate::air_motion::Ray { frac: t, point: h.pos, normal: h.normal, word: h.surface as u32 })
            }
            None => {
                // STANDIN (levels folder without course collision): `cWorldBoarder`(0xcf) cast against mesh triangles
                let (t, h) = world.air_wall_cast(&body);
                h.filter(|_| 0.0 < t).map(|h| crate::air_motion::Ray { frac: t, point: h.pos, normal: h.normal, word: 0 })
            }
        };
        if let Some(ray) = hit {
            self.air_wall_hit_up(&ray, up);
        }
    }

    /// What the air's wall ray hitting `wall` does to the rider (`AirMotion_Update` 0x108378 at `0x108a40..0x108e34`,
    /// rows G20c3c3 & E8p): `Boarder_Translate` 0x1267a0 by `1.1 * frac * normal`, then the glance (quaternion turned
    /// at most `0x3dd67750` rad, normal velocity stripped, no bounce) or `cPlayer::vf11` spray/rumble + `Boarder_Wipeout`.
    pub fn air_wall_hit(&mut self, wall: &crate::air_motion::Ray) {
        self.air_wall_hit_up(wall, self.board_frame()[2]);
    }

    fn air_wall_hit_up(&mut self, wall: &crate::air_motion::Ray, up: [f32; 4]) {
        let mut o = match &self.att {
            Some((o, _)) => *o,
            None => orient::placed_attitude(placed_heading(self.yaw), None),
        };
        let wall = *wall;
        let push = crate::air_motion::wall_push(&wall);
        // `Boarder_Translate` 0x1267a0 (`0x108a7c`) + `rider+0x140 += push` (`0x108a90`)
        if let Some(a) = &self.anim {
            a.translate_coll_body(push);
        }
        self.pos += ground_tick::port_dir(push) * 0.01;
        let mut vel = ground_tick::to_game(self.vel, 100.0, 0.0);
        match crate::air_motion::wall_bump(&mut vel, &mut o, up, &wall) {
            None => {
                self.vel = ground_tick::port_dir(vel) * 0.01;
                self.att = Some((o, self.yaw));
            }
            Some(vn2) => {
                if self.tube_class != u8::MAX {
                    // STANDIN: Megaplex tube glass steers the rider without crashing (row E9)
                    let v_glance = crate::probe::sub(vel, crate::probe::scale(wall.normal, vn2));
                    self.vel = ground_tick::port_dir(v_glance) * 0.01;
                    return;
                }
                // `cPlayer::vf11` 0x1532c0: `cBoarder::EmitBrakeSpray` 0x11a798 + `Rumble_Impact` 0x150a80 (`0x108df8`)
                self.crash_spray = Some((
                    ground_tick::port_dir(wall.point) * 0.01,
                    ground_tick::port_dir(vel) * 0.01,
                    ground_tick::port_dir(wall.normal),
                ));
                self.rumble_impact(vel, wall.normal);
                if self.crashed <= 0.0 {
                    let n = ground_tick::port_dir(wall.normal);
                    if self.wall_hit.is_none_or(|w| w.1 < self.vel.length()) {
                        self.wall_hit = Some((self.pos, self.vel.length()));
                    }
                    self.crash_kind = if n.dot(Vec3::new(self.yaw.cos(), 0.0, -self.yaw.sin())) > 0.0 { 2 } else { 3 };
                    self.crash_at = Some((ground_tick::port_dir(wall.point) * 0.01, n));
                    self.cause = "air wall";
                    self.wipe_out();
                }
            }
        }
    }

    /// The board bone's world matrix (rider+0x4a60..+0x4a90: its x, y, z rows and its position), which
    /// `Boarder_UpdateSkeleton` 0x12ae18 copies from the skeleton and `Rail_TryCapture` / `RailSlideMotion_Update` read.
    /// STANDIN until the skeleton runs (row G5): the board's frame ([`Rider::board_frame`]) with its rows as the rail
    /// code reads the bone's: x along the board (the frame's y, forward: the kind is the tangent's angle from x toward
    /// z), y up (its z), z across (its x). (The y row's sign as the rail tick shows it: `RailSlideMotion_Update` holds
    /// the bone on the rail, and with y up `Rail_TryCapture`'s window, 30 cm along y ± 45, takes a board from 15 cm
    /// over the rail to 75 cm under it, and one falling onto it passes its "not passed" test)
    pub fn board_bone_frame(&self) -> [[f32; 4]; 4] {
        if let Some(snap) = self.anim.as_ref().and_then(|a| a.pose_snapshot()) {
            return snap.board_bone_frame;
        }
        let f = self.board_frame();
        [f[1], f[2], f[0], f[3]]
    }

    /// Post-pivot board frame position `rider+0x4ad0` (`Boarder_UpdatePose` 0x129628 -> `pose::frame_where`: the
    /// pivot/hip bone in world game cm, which stays stationary at the center of spin/flip rotations instead of
    /// orbiting with the feet).
    pub fn pivot_frame_pos(&self) -> [f32; 3] {
        if let Some(snap) = self.anim.as_ref().and_then(|a| a.pose_snapshot()) {
            let p = snap.board_frame[3];
            return [p[0], p[1], p[2]];
        }
        let f0 = self.board_frame();
        let pivot = [0.0, 0.0, 91.7 * self.stats.scale];
        let motion = if self.crashed > 0.0 { 5 } else if self.rail.is_some() { 3 } else if self.grounded { 2 } else { 1 };
        let p = crate::pose::frame_where(f0, pivot, false, motion, self.up, self.body_off, self.stats.scale);
        [p[0], p[1], p[2]]
    }

    /// Body skin root position `rider+0x4498` (pelvis/hip bone world translation in game cm, used by
    /// `CamCamera_EvalLookAt` 0x1722e8 for `w34 == -1`).
    pub fn body_root_pos(&self) -> [f32; 3] {
        if let Some(snap) = self.anim.as_ref().and_then(|a| a.pose_snapshot()) {
            if let Some(root) = snap.body_world_mats.first() {
                return [root[3][0], root[3][1], root[3][2]];
            }
        }
        self.pivot_frame_pos()
    }
    /// `Rail_TryCapture` 0x125cb8 / `Landing_CheckAngles` 0x12ba78 clip gate (rows E8n, E8s, E8t):
    /// refuses capture/landing while layer-0 clip is type `0xe..=0x10` (grab, tweak, uber) without flag 4
    /// (`AnimCtl_TestClipFlag` 0x15ffb8 / `AnimClip_Advance` 0x15a030).
    pub fn capture_gated(&self) -> bool { !self.grab_safe() }
    /// Is the board free to land or capture a rail (no grab, tweak or uber clip short of its fourth marker;
    /// a clip whose fourth marker is `0xffff` never sets flag 4 and never clears the gate)?
    pub fn grab_safe(&self) -> bool {
        if let Some(a) = &self.anim {
            let t = a.clip_type(0);
            return !(matches!(t, 0xe..=0x10) && !a.test_flag(4, 0));
        }
        if self.trick_ctl.clip_type != 8 {
            return !self.trick_ctl.is_unsafe();
        }
        if self.uber > 0.0 {
            return self.active_uber_markers().is_past(4, self.uber);
        }
        if self.grab != 0 { return false; }
        match self.grab_out {
            // flag 4 is set once the clip's time is strictly past its fourth marker (`AnimClip_Advance` 0x15a030:
            // marker < hi, `0xffff` unused -> never clears; rows E8s & E8t)
            Some((g, f)) => self.grab_row_markers((g as usize - 1).min(14), self.grab_tw).is_past(4, f),
            None => true,
        }
    }

    /// Riding a rail (`RailSlideMotion_Update` 0x10b0d0 / `RailSlideControl_Update` 0x1073e0). The stick balances:
    /// for the first 0.6 s the board pulls itself to the middle of the rail, after that it drifts
    /// off one side unless you lean against it, and too far off you fall off (not a crash). Boost
    /// held with left / right turns the board a quarter turn (regular, sideways, fakie). There is
    /// no friction and no speed limit: a slow rider on an uphill rail rolls back.
    /// `RailSlideMotion_Update` 0x10b0d0 on the course's rail grid (rows G20c2c3, G1i2c): motion half only; control
    /// runs after `speed_limit` in [`Rider::rail_control_step`].
    /// Leaving a rail, the heading the game's board leaves with: the rail motion turns the attitude (rider+0x170) to
    /// the travel ([`ground_tick::rail_attitude`], `RailSlideMotion` 0x10bbb8) and keeps the board's turn on the rail
    /// in the animation's layers and facing and the stance word (the rail control's `CommitQuarterTurn` 0x107730,
    /// `PlayQueuedClip` 0x107628, `SwitchStance` 0x107fc8); nothing leaving the rail writes rider+0x1b4. So the port's
    /// twist comes out of the heading and the stance stays: the attitude's own heading on the game's rail, the
    /// travel's on the port's ([`Rider::rail_motion_poly`], whose heading is the travel's less the twist).
    fn rail_leave_heading(&mut self) {
        if let (true, Some((o, _))) = (self.rail_grid, self.att) {
            self.yaw = wrap(o.yaw - std::f32::consts::FRAC_PI_2);
            if let Some(a) = &mut self.att {
                a.1 = self.yaw;
            }
        } else {
            self.yaw = wrap(self.yaw + self.rail_twist);
        }
    }

    fn rail_motion_grid(&mut self, world: &CollisionWorld, course: &crate::course_ground::CourseGround, dt: f32) {
        let Some((ri, d, _)) = self.rail else { return };
        let o = match &self.att {
            Some((o, _)) => *o,
            None => orient::placed_attitude(placed_heading(self.yaw), None),
        };
        let push = if self.speed_timer > 0.0 { 1.0 } else { self.boost_lvl };
        self.boosting = 0.0 < push;
        let f = self.board_bone_frame();
        let mut m = ground_tick::RailMotion {
            pos: ground_tick::to_game(self.pos, 100.0, 1.0),
            vel: ground_tick::to_game(self.vel, 100.0, 0.0),
            orient: o,
            frame: [f[0], f[1], f[2]],
            board_pos: f[3],
            kind: self.rail_kind,
            blend: self.rail_blend,
            normal: ground_tick::game_dir(self.normal),
            hit_point: self.rail_hit,
            hit_word: self.rail_word,
            ticks: dt * 60.0,
            push,
            steer: self.rec.steer[0],
            x218: self.rec.steer[1],
            x21c: self.rec.steer[2],
            lean: self.rail_lean,
            time: self.rail_time,
        };
        let end = {
            let rw = course.rails.lock().unwrap_or_else(|e| e.into_inner());
            ground_tick::rail_slide_motion(&rw, &mut m)
        };
        self.pos = ground_tick::port_dir(m.pos) * 0.01;
        self.vel = ground_tick::port_dir(m.vel) * 0.01;
        self.normal = ground_tick::port_dir(m.normal);
        (self.rail_blend, self.rail_lean, self.rail_time, self.rail_hit, self.rail_word) = (m.blend, m.lean, m.time, m.hit_point, m.hit_word);
        self.att = Some((m.orient, self.yaw));
        self.grounded = false;
        self.air_time = 0.0;
        self.grind_time += dt;
        if end == ground_tick::RailEnd::TakeOff {
            self.rec.steer = [m.steer, m.x218, m.x21c];
            self.steer = -m.steer;
            let kind = (self.ctl == control_tick::NATURAL_AIR) as u32;
            self.rail_leave_heading();
            self.take_off();
            self.air_enter(world, kind);
            self.set_control(control_tick::NATURAL_AIR);
            self.rail = None;
            self.rail_grid = false;
            self.rail_cooldown = 0.45;
            self.end_grind();
        } else {
            let s = self.vel.length() * if self.vel.dot(self.forward()) < 0.0 { -1.0 } else { 1.0 };
            self.rail = Some((ri, d, s));
        }
    }

    /// Polyline fallback for `RailSlideMotion_Update` 0x10b0d0 (motion half only; control runs in
    /// [`Rider::rail_control_step`]).
    fn rail_motion_poly(&mut self, world: &CollisionWorld, rails: &Rails, dt: f32) {
        let Some((ri, mut d, mut s)) = self.rail else { return };
        self.rail_time += dt;
        let rail = &rails.0[ri];
        let (_, tan) = rail.at(d);
        let travel0 = tan * if s >= 0.0 { 1.0 } else { -1.0 };
        let board_up = ground_tick::game_dir(self.normal); // STANDIN for the board's up (+0x1a0) and, with `rail_lateral`, the closest point and the board's right (+0x190): rows G20c2c1, G20c2c3
        let lateral = ground_tick::rail_lateral(travel0, board_up, self.rail_off);
        s += -9.8 * tan.y * dt;
        let push = if self.speed_timer > 0.0 { 1.0 } else { self.boost_lvl };
        self.boosting = 0.0 < push;
        if push > 0.0 {
            s += s.signum() * 24.508232 * push * dt;
        }
        d += s * dt;
        let (p, tan) = rail.at(d);
        let travel = tan * if s >= 0.0 { 1.0 } else { -1.0 };
        let left = Vec3::Y.cross(travel).normalize_or(Vec3::X);

        let v = s.abs();
        let g = if v < 5.5556 { 0.5 } else { 0.09 * v };
        let gc = g.clamp(0.5, 2.0);
        let hh = (1.0 / (g * g)).clamp(1.0, 4.0);
        let mut k = if self.rail_time < 0.6 || tan.y.abs() > 0.92 { -5.0 } else { 1.8153523 };
        if self.rail_off.abs() < 0.025 && k > -1.0 { k = -1.0; }
        let o = if k >= 0.0 { self.rail_off.clamp(-0.2, 0.2) } else { self.rail_off };
        self.rail_off += (k * hh * o - self.steer * 1.4507674 * gc) * dt;

        self.pos = p + left * self.rail_off;
        self.vel = tan * s;
        self.rail_lean = ground_tick::rail_lean_angle(self.rail_lean, lateral, self.rail_kind, board_up[2]);
        self.normal = ground_tick::port_dir(ground_tick::rail_normal(ground_tick::game_dir(travel0), board_up, self.rail_lean));
        self.grounded = false;
        self.air_time = 0.0;
        self.grind_time += dt;

        let w = if self.rail_time < 0.6 { 1.0 } else { (1.0 - (self.rail_time - 0.6) * 1.6667).max(0.0) };
        let slide = self.rail_twist.sin().abs() > 0.7;
        let limit = if slide { 1.5 * w + 0.8 * (1.0 - w) } else { 0.5 * w + 0.3 * (1.0 - w) };
        let fell = self.rail_off.abs() > limit;
        if fell || d <= 0.0 || d >= rail.len() {
            if fell { self.vel += left * self.rail_off.signum() * 2.778; }
            let kind = (self.ctl == control_tick::NATURAL_AIR) as u32;
            self.rail_leave_heading();
            self.take_off();
            self.air_enter(world, kind);
            self.set_control(control_tick::NATURAL_AIR);
            self.rail = None;
            self.rail_cooldown = 0.45;
            self.end_grind();
        } else {
            self.rail = Some((ri, d, s));
        }
    }

    /// `Boarder_UpdateControl` 0x11c9a0 on a rail (`RailSlideControl_Update` 0x1073e0, `PrewindState_Update` 0x1050e8,
    /// `JumpControl_Update` 0x1046b0), after `cBoarder::vf7`'s speed limit.
    fn rail_control_step(&mut self, world: &CollisionWorld, rails: &Rails, input: &Input, dt: f32) {
        use std::f32::consts::FRAC_PI_2 as Q;
        let Some((ri, d, s)) = self.rail else { return };
        let hop = self.rail_control(input, dt);
        if let Some(flag) = self.reset_req.take() {
            self.request_reset(flag);
            return;
        }
        if self.rail_time > 0.0 {
            let turn = (self.rail_goal - self.rail_twist).clamp(-RAIL_TWIST * dt, RAIL_TWIST * dt);
            self.rail_twist += turn;
            self.rail_spun += turn.abs();
            self.rail_side_signed += self.rail_twist.sin() * dt;
            if self.rail_twist.sin().abs() > 0.7 { self.rail_side += dt; }
            if self.rail_grid {
                if let Some((o, _)) = self.att {
                    self.yaw = wrap(o.yaw - Q - self.rail_twist);
                    if let Some(a) = &mut self.att { a.1 = self.yaw; }
                }
            } else if let Some(rail) = rails.0.get(ri) {
                let (_, tan) = rail.at(d);
                let travel = tan * if s >= 0.0 { 1.0 } else { -1.0 };
                self.yaw = f32::atan2(-travel.x, -travel.z) - self.rail_twist;
            }
        }
        if hop {
            let c = self.jump_c;
            let up = if self.rail_grid {
                match self.att {
                    Some((o, _)) => ground_tick::port_dir(o.up),
                    None => self.board_up(),
                }
            } else {
                let (_, tan) = rails.0[ri].at(d);
                let travel = tan * if s >= 0.0 { 1.0 } else { -1.0 };
                let left = Vec3::Y.cross(travel).normalize_or(Vec3::X);
                let slide = self.rail_twist.sin().abs() > 0.7;
                let phi = (self.rail_off * 100.0 * if slide { 0.698 * 0.0125 } else { 0.349 * 0.0333 }).clamp(-0.8, 0.8);
                Vec3::Y * phi.cos() + left * self.rail_off.signum() * phi.abs().sin()
            };
            self.rail_leave_heading();
            self.apply_jump(c, self.normal, self.forward(), up, true);
            self.jump_c = 0.0;
            self.take_off();
            self.air_enter(world, 0);
            self.spin_enter_game();
            self.rail = None;
            self.rail_grid = false;
            self.rail_cooldown = 0.45;
            self.end_grind();
        }
    }

}

/// What the course's AI paths tell the opponents, per point of the racing line: the speed to ride
/// at (m/s) and where to crouch for a jump (let go where the zone ends).
/// The landing share past which a rider celebrates, by its level (stats+0x74; the table at 0x3625c8)
const CELEBRATE_AT: [f32; 10] = [0.75, 0.68, 0.6, 0.55, 0.5, 0.45, 0.4, 0.35, 0.3, 0.25];

/// An angle wrapped to −π..π.
pub fn wrap(a: f32) -> f32 { (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI }
impl Rider {
    /// The gate clip's markers (normalised): leaning forward goes to m0, the push-out fires at m1.
    /// STANDIN: the port's phases, used only with no animation attached (the game reads the clips' markers)
    pub fn gate_markers(&self) -> (f32, f32) { if self.stats.kind == 2 { (0.4, 0.8) } else { (16.0 / 30.0, 20.0 / 30.0) } }
    /// In the start gate and not yet pushed off (states 8 and 9 in motion 4): the rider stands
    pub fn in_gate(&self) -> bool {
        matches!(self.ctl, control_tick::GATE_ANTICIPATE | control_tick::GATE_LAUNCH) && self.motion == 4
    }
    /// Held at the start: in the gate ([`Self::in_gate`]) or sitting and getting up from it (0x11, 0x12) where it
    /// was placed (motion 4): the host reads no pad and asks no reset for it
    pub fn held_at_start(&self) -> bool {
        self.in_gate() || self.sitting()
    }
    /// Sitting at the start (0x11, motion 4) or getting up from it (0x12, motion 6)
    pub fn sitting(&self) -> bool {
        matches!((self.ctl, self.motion), (control_tick::SIT_AND_WAIT, 4) | (control_tick::GETUP_FROM_SIT, 6))
    }
    /// `Boarder_SetStartState` 0x11a7d0(rider, gate) after `Boarder_PlaceAtStart`: state 8 (the gate) for a nonzero
    /// flag, else 0x11. STANDIN: the HUD item it clears first (`HUD_ShowItem`) is the app's
    pub fn set_start_state(&mut self, gate: bool) {
        self.set_control(if gate { control_tick::GATE_ANTICIPATE } else { control_tick::SIT_AND_WAIT });
    }
    /// `Boarder_LaunchFromGate` 0x11a7b0 (at GO): from the gate's anticipation (8) to its launch (9)
    pub fn launch_from_gate(&mut self) {
        if self.ctl == control_tick::GATE_ANTICIPATE {
            self.set_control(control_tick::GATE_LAUNCH);
        }
    }
}

/// The grab an uber clip starts from: "bxUT_MTINDY" -> "INDY" (after the two-letter style).
fn uber_grab(clip: &str) -> &str { clip.split_once("UT_").map_or("", |(_, r)| r.get(2..).unwrap_or("")) }

/// The original's names for big spin-and-flip combinations (`Score_BuildTrickId`, table 0x320cf0):
/// (backside?, half turns of spin, flips: + front / - back) -> name.
fn special_trick(bs: bool, h: u32, f: i32) -> Option<&'static str> {
    Some(match (bs, h, f) {
        (true, 4, 3) => "Ambulance Trip", (true, 4, -3) => "Shell Cracker",
        (false, 5, 2) => "Full On", (false, 5, 3) => "Nose Picker", (false, 5, -2) => "Tripped Out", (false, 5, -3) => "Chunks",
        (true, 5, 2) => "Mindless", (true, 5, 3) => "Ligament", (true, 5, -2) => "Crippled Squirrel", (true, 5, -3) => "Deathwish",
        (false, 6, 3) => "Horrifying", (false, 6, -3) => "Heimlich", (true, 6, 3) => "Cartilage", (true, 6, -3) => "Iron Lung",
        (false, 7, 2) => "Breakdancer", (false, 7, 3) => "Gross", (false, 7, -2) => "Plain Brown Wrapper", (false, 7, -3) => "Gargle",
        (true, 7, 2) => "Banzai", (true, 7, 3) => "Hospitalized", (true, 7, -2) => "Montezuma", (true, 7, -3) => "Multiple Fracture",
        (false, 8, 2) => "Scratch Artist", (false, 8, 3) => "Backwash", (false, 8, -2) => "Brown Bag", (false, 8, -3) => "Roadkill",
        (true, 8, 2) => "Shiny", (true, 8, 3) => "Life Insurance", (true, 8, -2) => "Homesick", (true, 8, -3) => "Roadkill",
        (false, 9, 2) => "Famous", (false, 9, -2) => "Lunch Box", (true, 9, 2) => "Torpedo", (true, 9, -2) => "Double Jointed",
        (false, 10, 2) => "DJ", (false, 10, -2) => "Grab Bag", (true, 10, 2) => "Twister", (true, 10, -2) => "Spider",
        _ => return None,
    })
}
/// The trick's name as the original writes it (`Score_FormatTrickName` 0x1551c0): prefix, side, spin,
/// flips (Rodeo / Misty when every flip carries 540 of spin), special name, the spin after the
/// flips, grabs ("To Late" a second one, "Combo Grab" for three), and "Air" / "To Fakie" / "To Rail".
/// `spin` is the game's sign (positive = backside); returns "" for nothing done.
pub fn trick_name(spin: f32, flip: f32, switch: bool, from_rail: bool, onto_rail: bool, to_fakie: bool, grabs: &[String]) -> String {
    use std::f32::consts::PI;
    let s = (spin / PI).round() as i32 * if switch { -1 } else { 1 };
    let fl = (flip / (2.0 * PI)).round() as i32;
    let (h, f) = (s.unsigned_abs(), fl.unsigned_abs());
    if h == 0 && f == 0 && grabs.is_empty() { return String::new(); }
    if h > 10 || f > 3 { return "???".into(); }
    let c = f.min(h / 3);
    let mut out = String::new();
    out += if from_rail { if switch { "Rail To Switch " } else { "Rail To " } } else if switch { "Switch " } else { "" };
    let special = special_trick(s > 0, h, fl);
    let mut after = false;
    match special {
        Some(n) => { out += n; out += " "; }
        None => {
            if s != 0 { out += if s > 0 { "BS " } else { "FS " }; }
            if f == 0 && h > 0 { out += &format!("{} ", h * 180); }
            if f > 0 {
                out += ["", "", "Double ", "Triple "][f as usize];
                out += if c == f { if fl < 0 { "Rodeo " } else { "Misty " } } else if fl < 0 { "Back Flip " } else { "Front Flip " };
            }
        }
    }
    if f > 0 && h > 0 && h != 3 * f && h <= 10 { out += &format!("{} ", h * 180); after = true; }
    let mut list: Vec<&String> = Vec::new();
    for g in grabs { if list.last() != Some(&g) { list.push(g); } }
    if let Some(g) = list.first() { out += g; out += " "; }
    if list.len() >= 2 { out += "To Late "; out += if list.len() >= 3 { "Combo Grab " } else { list[1] }; out += " "; }
    if onto_rail { out += "To Rail"; }
    else if special.is_none() && (c == 0 || after) {
        if to_fakie && !switch { out += "To Fakie"; }
        else if h == 0 && f == 0 && !list.is_empty() { out += "Air"; }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}


/// A new score object (`Score_Init` 0x1553a8: reset, then banked).
pub fn new_score() -> Score {
    let mut s = Score { rider_418: -1, ..Score::default() };
    s.reset();
    s.bank_points();
    s
}

/// The weight attribute (kg) as the game's weight byte (stats+0x1e). STANDIN: taken as the kilograms.
pub fn stat_byte_w(kg: f32) -> u8 {
    kg.round().clamp(0.0, 255.0) as u8
}

/// One of our 0..1 attributes as the game's stat byte. STANDIN: our stats are fractions of the game's bytes.
pub fn stat_byte(x: f32) -> u8 {
    (x * 255.0).round().clamp(0.0, 255.0) as u8
}

/// The game's clip id for a grab, tweak or uber by its name: its grab id in the trick-name table (0x320b58), then
/// the clip `Scoring_OnTrickEvent` maps to it. 0 if the name is not there.
pub fn grab_clip(name: &str) -> u32 {
    use tricky_data::trick_names as t;
    let want = format!("{name} ");
    let first = ((t::GRAB - t::BASE) / 4) as usize;
    let Some(id) = (0..0x66u32).find(|k| t::WORDS.get(first + *k as usize).copied().flatten() == Some(want.as_str())) else { return 0 };
    (0x278..0x2dc).find(|c| crate::score::grab_of_clip(*c).0 == id).unwrap_or(0)
}

/// `cBoarder::vf7` 0x117198 after the motion: +0x2f0 × 0.98; +0x2e4 × 0.95603746, over 4.492007 0 and
/// `Boarder_RequestReset` 0x118f10; +0x300 × 0.9782825, over 12.002146 the same. Returns whether a reset is asked.
/// `ticks` is the number of 60 Hz ticks (the factors raised to it: STANDIN for the port's variable step, exact at
/// one). The caller's reset is [`Rider::request_reset`] with +0x304 = 1; the third reset, under the world, is
/// [`Rider::below_world`]. Not ported: the reset's own checks (+0x418, `AIP_CanResetAt`).
pub fn impact_tick(impact: &mut f32, n: &mut [f32; 4], knocks: &mut f32, ticks: f32) -> bool {
    let one = ticks == 1.0;
    let f = |k: f32| if one { k } else { k.powf(ticks) };
    let shrink = f(f32::from_bits(0x3f7a_e148));
    for c in n.iter_mut() {
        *c *= shrink;
    }
    let mut reset = false;
    *impact *= f(0.956_037_46);
    if 4.492_007 < *impact {
        *impact = 0.0;
        reset = true;
    }
    *knocks *= f(0.978_282_5);
    if 12.002_146 < *knocks {
        *knocks = 0.0;
        reset = true;
    }
    reset
}
