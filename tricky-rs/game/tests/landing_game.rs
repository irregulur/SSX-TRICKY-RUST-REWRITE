//! The landing as the game decides it (board row G20c3; TRICKY_DISC for gari's `.pbd`, `.ltg` and `.ssf`, skipped
//! without it): a rider in the air over gari's snow with its attitude kept lands through `Landing_CheckAngles` and
//! `Landing_ChooseState` (`Rider::land_as_game`). Level and forwards: clean, no hard landing. Turned round: clean too
//! (soft and slow enough), riding switch. Nose up 50° (the roll under −π/4) or falling 30 m/s into the snow (over
//! 27.77): a hard landing (state 0xb) for its landing clip. An uber not yet done (a clip of type 0xe short of its
//! safe point): refused, down.

use glam::Vec3;
use std::sync::Arc;
use tricky_game::collide::CollisionWorld;
use tricky_game::course_ground::CourseGround;
use tricky_game::rails::Rails;
use tricky_game::rider::{Input, Rider};

type V4 = [f32; 4];

fn course() -> Option<(CourseGround, tricky_data::pbd::Pbd)> {
    let disc = std::env::var("TRICKY_DISC").ok()?;
    let mut files = tricky_data::big::Files::new(tricky_data::disc::Disc::open(&disc).ok()?);
    files.mount("data/models/gari.big").ok()?;
    let mut get = |ext: &str| files.load(&format!("|data/models/gari.{ext}")).ok().flatten();
    let (pbd, ltg, ssf) = (get("pbd")?, get("ltg")?, get("ssf")?);
    Some((CourseGround::new(&pbd, &ltg, &ssf)?, tricky_data::pbd::Pbd::parse(&pbd)?))
}
fn port(v: V4) -> Vec3 {
    Vec3::new(v[0], v[2], -v[1]) * 0.01
}

/// Flat snow (normal z over 0.97, a skiable surface, clear of touch objects along the drop path) under one of the
/// rails' points, 3 m down at most
fn flat_snow(cg: &CourseGround, pbd: &tricky_data::pbd::Pbd) -> V4 {
    for seg in pbd.segments.iter() {
        let f = |i: usize| f32::from_bits(seg[i]);
        for dx in [0.0f32, 400.0, -400.0] {
            let p = [f(12) + dx, f(13) + dx, f(14) + 100.0, 1.0];
            let mut q = tricky_game::worldline::WorldLine::new(0.0, p, [p[0], p[1], p[2] - 600.0, 1.0], 0);
            let (t, h) = cg.ray_cast(&mut q, false, None, &|_| false);
            if let Some(h) = h.filter(|_| 0.0 <= t) {
                if 0.97 < h.normal[2] && !matches!(h.surface, 0 | 6 | 10) {
                    // Check the air drop corridor (+40 cm, flying along +x) is free of bouncy touch objects (row E8q).
                    let clear = [0.0f32, 100.0, 200.0].into_iter().all(|ox| {
                        let r = Rider::new(port([h.pos[0] + ox, h.pos[1], h.pos[2] + 40.0, 1.0]), -std::f32::consts::FRAC_PI_2);
                        let b = r.bind_body();
                        let mut iq = tricky_game::worldboarder::WorldBoarder::new(&b, 1);
                        iq.front_only = true;
                        cg.query_instances(&mut iq, false, &|_| false).0 < 0.0
                    });
                    if clear {
                        return h.pos;
                    }
                }
            }
        }
    }
    panic!("no flat snow");
}

/// A rider 40 cm over the snow at `at`, flying along +x at 1000 cm/s and down at `fall`, its board turned `turn`
/// about the up axis from the travel and pitched nose down by `nose`: ticks until it is down on the snow or put down
fn drop(world: &CollisionWorld, at: V4, turn: f32, nose: f32, fall: f32) -> Rider {
    drop_full(world, at, turn, nose, fall, &|_| {})
}

/// [`drop`] level and forwards, with `set` done to the rider first
fn drop_with(world: &CollisionWorld, at: V4, set: impl Fn(&mut Rider)) -> Rider {
    drop_full(world, at, 0.0, 0.0, 200.0, &set)
}

fn drop_full(world: &CollisionWorld, at: V4, turn: f32, nose: f32, fall: f32, set: &dyn Fn(&mut Rider)) -> Rider {
    let heading = turn;
    let mut r = Rider::new(port([at[0], at[1], at[2] + 40.0, 1.0]), tricky_game::rider::wrap(heading - std::f32::consts::FRAC_PI_2));
    let (fx, fy) = (heading.cos(), heading.sin());
    let up = [nose.sin() * fx, nose.sin() * fy, nose.cos(), 0.0];
    r.att = Some((tricky_game::orient::placed_attitude(heading, Some(up)), r.yaw));
    r.grounded = false;
    r.air_time = 0.5;
    r.vel = port([1000.0, 0.0, -fall, 0.0]);
    set(&mut r);
    for _ in 0..30 {
        r.step(world, &Rails::default(), Input::default(), 1.0 / 60.0);
        if r.grounded || r.crashed > 0.0 {
            break;
        }
    }
    r
}

#[test]
fn landings_are_the_games() {
    let Some((cg, pbd)) = course() else { return };
    let at = flat_snow(&cg, &pbd);
    let mut world = CollisionWorld::default();
    world.min_y = -1e9;
    world.course = Some(Arc::new(cg));
    let pi = std::f32::consts::PI;
    let clean = drop(&world, at, 0.0, 0.0, 200.0);
    println!("clean: grounded {} crashed {} hard {:.2} switch {}", clean.grounded, clean.crashed, clean.hard_land, clean.switch);
    assert!(clean.grounded && clean.crashed <= 0.0 && clean.hard_land == 0.0, "a clean landing");
    let mut back = drop(&world, at, pi, 0.0, 200.0);
    println!("turned round: grounded {} crashed {} hard {:.2} switch {}", back.grounded, back.crashed, back.hard_land, back.switch);
    // (`Landing_ChooseState` 0x109308 does not turn a non-alpine board: it lands backward, then its first ground tick
    // reverts it, `GroundMotion_Update` 0x10a0d8 → state 4 `ChangeFakieControl_Enter`, riding switch)
    assert!(back.grounded && back.crashed <= 0.0 && back.switch == clean.switch && back.hard_land == 0.0, "backwards: clean, not turned yet");
    back.step(&world, &Rails::default(), Input::default(), 1.0 / 60.0);
    // (the board turned half round to the travel; with no animation attached the revert's clip is over at once, so
    // the control tick goes on to cruise 3 the same tick)
    let along = back.forward().dot(back.vel.normalize());
    assert!(back.grounded && back.switch != clean.switch && along > 0.9 && back.ctl == tricky_game::rider::control_tick::CRUISE, "backwards: the revert, switch ({along})");
    let nose_up = drop(&world, at, 0.0, -50f32.to_radians(), 200.0);
    println!("nose up 50°: grounded {} crashed {} cause {} hard {:.2}", nose_up.grounded, nose_up.crashed, nose_up.cause, nose_up.hard_land);
    // (`Landing_ChooseState`: forwards, the roll under −π/4, firm: clip 0x242; held for its length)
    let len = |clip: u16| tricky_game::rider::wipeout::clip_frames(clip, nose_up.stats.kind as u8) / 30.0;
    assert!(nose_up.crashed <= 0.0 && nose_up.hard_land == len(0x242), "nose up: hard, clip 0x242's length ({})", len(0x242));
    let fast = drop(&world, at, 0.0, 0.0, 3000.0);
    println!("falling 30 m/s: grounded {} crashed {} hard {:.2}", fast.grounded, fast.crashed, fast.hard_land);
    // (forwards, soft, not firm: clip 0x23e)
    assert!(fast.crashed <= 0.0 && fast.hard_land == len(0x23e), "fast into the snow: hard, clip 0x23e's length ({})", len(0x23e));
    // an uber short of its fourth marker (clip type 0x10 without flag 4): the check refuses the landing
    let uber = drop_with(&world, at, |r| {
        r.uber = 1.0;
    });
    println!("uber cut short: crashed {} cause {}", uber.crashed, uber.cause);
    assert!(uber.crashed > 0.0 && uber.cause == "grab", "an uber short of marker 4: down");

    // E8t: an uber past its real `.afl` fourth marker lands cleanly; a `0xffff` fourth marker always crashes.
    let mut bank = tricky_data::afl::ClipMarkerBank::new();
    bank.insert("bxUT_MTINDY", tricky_data::afl::ClipMarkers { frames: 61, markers: [10, tricky_data::afl::MARKER_UNUSED, 51, 51] });
    bank.insert("bxUT_NOM4", tricky_data::afl::ClipMarkers { frames: 61, markers: [10, tricky_data::afl::MARKER_UNUSED, 51, tricky_data::afl::MARKER_UNUSED] });
    let bank = Arc::new(bank);
    let uber_ok = drop_with(&world, at, |r| {
        r.attach_clip_markers(bank.clone());
        r.ubers = vec![("bxUT_MTINDY".into(), 61.0)];
        r.uber_id = 0;
        r.uber = 52.0; // strictly past m4 = 51, well before clip end 61
    });
    assert!(uber_ok.grounded && uber_ok.crashed <= 0.0, "uber past real .afl marker 4 must land cleanly");
    let uber_nom4 = drop_with(&world, at, |r| {
        r.attach_clip_markers(bank.clone());
        r.ubers = vec![("bxUT_NOM4".into(), 61.0)];
        r.uber_id = 0;
        r.uber = 60.0;
    });
    assert!(uber_nom4.crashed > 0.0 && uber_nom4.cause == "grab", "0xffff fourth marker must never clear landing gate");

    // E8r: steep backflip (`flip = -1.50`, board positioned right at snow level so the board lands first, even
    // with upright `att`): `Landing_CheckAngles` folds `flip` into `att` via `SpinControl_Exit` 0x1029d0 before
    // checking angles -> crashes via `Landing_CheckAngles`!
    let steep_flip = drop_with(&world, at, |r| {
        r.flip = -1.50;
        r.stats.bytes[8] = 0;
        let board_z = r.board_frame()[3][2];
        r.pos.y -= (board_z - (at[2] + 5.0)) * 0.01;
    });
    println!("steep backflip: crashed {} cause {}", steep_flip.crashed, steep_flip.cause);
    assert!(steep_flip.crashed > 0.0 && steep_flip.cause == "landing angle", "steep bad flip must crash via Landing_CheckAngles");

    // E7c3j: fully upside-down backflip (`flip = pi`) dropped from above snow: the pivot-rotated body places the
    // head below the board, so `AirMotion_Update`'s `0xcf` upper-body wall ray catches the head hitting snow first.
    let mid_flip = drop_with(&world, at, |r| {
        r.flip = pi;
    });
    println!("mid backflip: crashed {} cause {}", mid_flip.crashed, mid_flip.cause);
    assert!(mid_flip.crashed > 0.0 && mid_flip.cause == "air wall", "fully upside-down flip hits head on snow first via 0xcf air wall");

    // E8r: short hop (`air_time = 0.05 <= 0.15`) STILL goes through `AirMotion_Update` landing (no artificial
    // `air_time > 0.15` gate): clears `predict.t_land`, sets `land_fall > 0`, and catches a bad flip/grab!
    let short_hop = drop_with(&world, at, |r| {
        r.air_time = 0.02;
        r.predict.t_land = 0.5;
        r.predict.word = u32::MAX;
    });
    assert!(short_hop.grounded && short_hop.crashed <= 0.0, "clean short hop lands");
    assert_eq!(short_hop.predict.t_land, 0.0, "AirPredict_ClearLandTime 0x123f00 clears predict.t_land");
    assert!(short_hop.land_fall > 0.0, "AirMotion_Update records rider+0x798 fall speed");

    // E8r: live `AnimHost` landing uses real `PoseBlend` pivot bone, blends out layer-1 type 0x1a clip, and
    // transitions cleanly into `LAND_NORMAL` (0xc) on clip `0x1ff`.
    if let Ok(elf_path) = std::env::var("TRICKY_ELF") {
        if let (Ok(elf), Ok(disc)) = (std::fs::read(&elf_path), std::env::var("TRICKY_DISC")) {
            let mut files = tricky_data::big::Files::new(tricky_data::disc::Disc::open(&disc).unwrap());
            files.mount_game_archives().unwrap();
            let body = tricky_data::character::CharModel::rider_from_disc(&mut files, "mac").unwrap();
            let brd = tricky_data::character::CharModel::board_from_disc(&mut files, Some("Fr")).unwrap();
            let body_bones = body.slot_raw_bones(0);
            let brd_bones = brd.slot_raw_bones(1);
            let roster = [tricky_game::animhost::RosterEntry { character: 2, board_class: 1, load_uber: true }];
            let mut host = tricky_game::animhost::AnimHost::from_disc(&elf, &mut files, &roster).unwrap();
            let slot = host.add_rider(2, 1, 1.0, &[(0, &body_bones), (1, &brd_bones)]);
            host.set_board_ik_points(slot, &brd.ik_points);
            let anim = tricky_game::animhost::RiderAnim::new(Arc::new(std::sync::Mutex::new(host)), slot);
            let live = drop_with(&world, at, |r| {
                r.data = &tricky_game::trickdata::RIDERS[2];
                r.stats.kind = 1;
                r.attach_anim(anim.clone());
            });
            assert!(live.grounded && live.crashed <= 0.0, "live AnimHost clean landing");
            assert_eq!(live.ctl, tricky_game::rider::control_tick::LAND_NORMAL, "Landing_ChooseState -> LAND_NORMAL (0xc)");
            assert_eq!(anim.clip(0), 0x1ff, "Landing_ChooseState plays clip 0x1ff");
            assert!(live.land_fall > 0.0, "recorded landing fall speed");
            // G5f: `LandNormalControl_Enter` 0x1049f8, crouched past a quarter: the arms clip on layer 1 (straight)
            println!("land crouch {} layer 1 {:#x}", live.land_normal_ctl.crouch, anim.clip(1));
            assert!(live.land_normal_ctl.crouch <= 0.25 || anim.clip(1) == 0x20c, "the arms clip 0x20c on layer 1");
            let firm = drop_full(&world, at, 0.0, 0.0, 900.0, &|r| {
                r.data = &tricky_game::trickdata::RIDERS[2];
                r.stats.kind = 1;
                r.attach_anim(anim.clone());
            });
            println!("firm: ctl {:#x} crouch {} layer 1 {:#x}", firm.ctl, firm.land_normal_ctl.crouch, anim.clip(1));
            assert!(firm.ctl != tricky_game::rider::control_tick::LAND_NORMAL || anim.clip(1) == 0x20c, "the arms clip 0x20c after a firm landing");
            // G5g: `Boarder_PlayCelebrate` 0x128150 while layer 1 plays a clip of type 8: clip 0x214, the timer cleared,
            // the speech asked; `Boarder_UpdateLeanAnim` 0x127918 with the direction to the side: clip 0x206 (or 0x205)
            // (type 8 is an empty layer: wait for the arms clip to end)
            let mut firm = firm;
            for _ in 0..300 {
                if anim.clip_type(1) == 8 {
                    break;
                }
                firm.step(&world, &Rails::default(), Input::default(), 1.0 / 60.0);
            }
            println!("layer 1 {:#x} type {} ctl {}", anim.clip(1), anim.clip_type(1), firm.ctl);
            assert_eq!(anim.clip_type(1), 8, "layer 1 empty again");
            {
                firm.set_control(tricky_game::rider::control_tick::CRUISE);
                firm.start_celebrate(0.8);
                firm.speech.clear();
                firm.step(&world, &Rails::default(), Input::default(), 1.0 / 60.0);
                let layers: Vec<u32> = (0..4).map(|k| anim.clip(k)).collect();
                println!("celebrate: layers {layers:x?} timer {} speech {:?}", firm.celebrate, firm.speech);
                assert!(layers.contains(&0x214) && firm.celebrate == -1, "the celebration clip 0x214");
                assert!(firm.speech.iter().any(|s| matches!(s, tricky_game::rider::RiderSpeech::Celebrate(a) if *a == 0.8)), "Speech_Celebrate");
            }
            anim.update_lean_anim(1.0, 0.0, 0, &mut tricky_game::rand::rand_game);
            let layers: Vec<u32> = (0..4).map(|k| anim.clip(k)).collect();
            println!("lean: layers {layers:x?}");
            assert!(layers.contains(&0x206), "the lean clip 0x206 for a direction to the side");

            // G5h: the race around a computer rider (race place 1, a grudge against rider 0, 5 m off): with rider 0
            // behind (180° off the heading), `CruiseControl_LookBack` 0x1033d0's timer reaches 1.0 two ticks before
            // `Ride_AITauntCheck` 0x103660's 1.025, so the head turns (0x20f / 0x210) and no taunt; with rider 0 off to
            // the side (90°: past the taunt's 60°, short of the look's 120°) the taunt: clip 0x213 / 0x212 by the side
            // against the stance, and `Speech_OnAITaunt` against rider 0
            for side in [false, true] {
                // (held standing: riding on, the rider runs into an object near this spot and stumbles, G20c3g)
                let mut ai = firm.clone();
                ai.seat = tricky_game::rider::RaceSeat { riders: 2, me: 1, grudge: tricky_game::aicomp::GrudgeOf { on: 1, target: 0, level: 2, cooled: 0 }, ..Default::default() };
                ai.set_control(tricky_game::rider::control_tick::CRUISE);
                ai.speech.clear();
                let (mut taunt, mut look) = (None, None);
                for t in 0..600 {
                    // rider 0 kept where it is against the heading (+0x1b0) as the rider turns
                    let heading = ai.yaw + std::f32::consts::FRAC_PI_2;
                    ai.seat.pairs[0] = [500.0, heading + if side { std::f32::consts::FRAC_PI_2 } else { std::f32::consts::PI }];
                    (ai.vel, ai.knocks, ai.impact) = (Vec3::ZERO, 0.0, 0.0);
                    let l1 = anim.clip(1);
                    ai.step(&world, &Rails::default(), Input::default(), 1.0 / 60.0);
                    if ai.speech.iter().any(|s| matches!(s, tricky_game::rider::RiderSpeech::AiTaunt { at: 0 })) {
                        taunt = Some((t, anim.clip(1)));
                        break;
                    }
                    // (the animation is shared by the clones: a head turn started this tick)
                    if look.is_none() && anim.clip(1) != l1 && matches!(anim.clip(1), 0x20f | 0x210) {
                        look = Some(t);
                    }
                }
                println!("rider 0 {}: taunt {taunt:x?} look back {look:?} stance {}", if side { "to the side" } else { "behind" }, ai.stance());
                if side {
                    let want = if ai.stance() == 0 { 0x213 } else { 0x212 };
                    assert_eq!(taunt.map(|t| t.1), Some(want), "the taunt and its side clip");
                    assert!(look.is_none(), "no look back for a rider 90° off");
                } else {
                    assert!(taunt.is_none() && look.is_some(), "the look back, not the taunt, for a rider behind");
                }
            }

            // G20c3g: `Boarder_Stumble` 0x124dd0 from the cruise, knocked from the side (the board's side +0x190):
            // −0.02 to the meter (`Boarder_AddMeter`), a side clip (0x246 / 0x247, or 0x248 / 0x249 fast), `Speech_OnStumble`, state 2
            // (`BumpControl_Enter`: the side lean record +0x268's rate 2, target 0); `BumpControl_Update` while the clip plays
            // (type 1), then cruise 3 with `BumpControl_Exit`'s brake and crouch records and the turn at 0
            {
                let mut st = firm.clone();
                st.vel = Vec3::ZERO;
                st.set_control(tricky_game::rider::control_tick::CRUISE);
                st.boost = 0.5;
                st.speech.clear();
                let side = st.game_attitude().side;
                st.stumble(side, false);
                let clip0 = anim.clip(0);
                println!("stumble: ctl {} clip {clip0:#x} type {} meter {} lean {:?} speech {:?}", st.ctl, anim.clip_type(0), st.boost, st.vf7.eases[4], st.speech);
                assert_eq!(st.ctl, tricky_game::rider::control_tick::BUMP, "the bump state");
                assert!((0x246..=0x249).contains(&clip0), "a side stumble clip");
                assert!(st.boost < 0.5, "−0.02 to the meter (`Boarder_AddMeter`, scaled by the meter stat)");
                assert_eq!(&st.vf7.eases[4][1..], &[2.0, 0.0], "BumpControl_Enter's side lean record (+0x26c, +0x270)");
                assert!(st.speech.iter().any(|s| matches!(s, tricky_game::rider::RiderSpeech::Stumble { .. })), "Speech_OnStumble");
                // a second knock in state 2: no meter, no new clip
                let m = st.boost;
                st.stumble(side, false);
                assert_eq!((st.boost, anim.clip(0)), (m, clip0), "no stumble in state 2");
                let mut ticks = 0;
                while st.ctl == tricky_game::rider::control_tick::BUMP && ticks < 300 {
                    // (held still, the knocks of the object next to this spot cleared: they would reset the rider)
                    (st.vel, st.knocks, st.impact) = (Vec3::ZERO, 0.0, 0.0);
                    st.step(&world, &Rails::default(), Input::default(), 1.0 / 60.0);
                    ticks += 1;
                }
                println!("bump over after {ticks} ticks: ctl {} clip {:#x} brake {:?} crouch {:?} bump {:?}", st.ctl, anim.clip(0), st.rec.brake, st.rec.crouch, st.bump);
                assert!(ticks > 10, "the bump lasts the clip");
                assert_eq!(st.ctl, tricky_game::rider::control_tick::CRUISE, "back to cruise");
                assert_eq!((st.bump.turn, st.bump.done), (0.0, 0.0), "BumpControl_Exit clears the turn");
            }
            // a fast side stumble (over 1388.89 cm/s): 0x248 / 0x249 and a turn for the bump (+0x618: 0, ±π, ±2π,
            // `Rand_Game` % 5) that `BumpControl_Update` turns the board through with the clip's phase
            {
                let mut st = firm.clone();
                st.set_control(tricky_game::rider::control_tick::CRUISE);
                let o = st.game_attitude();
                st.vel = Vec3::new(o.fwd[0], o.fwd[2], -o.fwd[1]) * 15.0;
                st.stumble(o.side, false);
                let (turn, clip) = (st.bump.turn, anim.clip(0));
                println!("fast stumble: clip {clip:#x} turn {turn}");
                assert!(matches!(clip, 0x248 | 0x249), "a fast side clip");
                assert!(tricky_game::hit::LEANS.contains(&turn), "the turn from the table at 0x368540");
                // each tick `Boarder_RotateAboutAxis`(done − now): the heading turns by the step the phase took (the
                // first ticks also meet the object next to this spot, whose wall turns the heading too)
                let (mut ticks, mut matched, mut done) = (0, 0, 0.0);
                while st.ctl == tricky_game::rider::control_tick::BUMP && ticks < 300 {
                    (st.vel, st.knocks, st.impact) = (Vec3::ZERO, 0.0, 0.0);
                    let (y, d) = (st.yaw, st.bump.done);
                    st.step(&world, &Rails::default(), Input::default(), 1.0 / 60.0);
                    if st.ctl == tricky_game::rider::control_tick::BUMP {
                        done = st.bump.done;
                        if (tricky_game::rider::wrap(st.yaw - y) + (done - d)).abs() < 1e-3 && done != d {
                            matched += 1;
                        }
                    }
                    ticks += 1;
                }
                println!("fast stumble over after {ticks} ticks: {matched} turned by the step, done {done}, ctl {}", st.ctl);
                assert!(ticks > 10 && matched + 8 >= ticks, "the board turned by the bump's steps");
                assert!((done - turn).abs() < 1e-4, "the whole turn by the clip's end");
                assert_eq!((st.ctl, st.bump.turn, st.bump.done), (tricky_game::rider::control_tick::CRUISE, 0.0, 0.0), "out of the bump");
            }
            // `CruiseControl_Exit` 0x1033c0: `Boarder_UpdateBoost`(0, 0), the boost level off
            {
                let mut b = firm.clone();
                b.set_control(tricky_game::rider::control_tick::CRUISE);
                b.boost_lvl = 0.7;
                b.set_control(tricky_game::rider::control_tick::PREWIND);
                assert_eq!(b.boost_lvl, 0.0, "the cruise's exit turns the boost off");
            }

            // G20c3f: landing backward, the first ground tick reverts (state 4, clip 0x200); the clip runs on into
            // 0x1ff (the disc's clip chain), so `ChangeFakieControl_Update` goes to cruise 3 (5 only after clip 0x202)
            let mut back = drop_full(&world, at, std::f32::consts::PI, 0.0, 200.0, &|r| {
                r.data = &tricky_game::trickdata::RIDERS[2];
                r.stats.kind = 1;
                r.attach_anim(anim.clone());
            });
            let sw = back.switch;
            back.step(&world, &Rails::default(), Input::default(), 1.0 / 60.0);
            assert_eq!(back.ctl, tricky_game::rider::control_tick::CHANGE_FAKIE, "the revert: ChangeFakieControl (4)");
            assert_eq!(anim.clip(0), 0x200, "ChangeFakieControl_Enter plays 0x200");
            assert!(back.switch != sw, "the revert rides switch");
            let mut seen = vec![back.ctl];
            for _ in 0..600 {
                back.step(&world, &Rails::default(), Input::default(), 1.0 / 60.0);
                if seen.last() != Some(&back.ctl) {
                    seen.push(back.ctl);
                }
                if back.ctl == tricky_game::rider::control_tick::CRUISE {
                    break;
                }
            }
            println!("revert states {seen:x?}, clip {:#x}", anim.clip(0));
            assert_eq!(seen, [4, 3], "change fakie, then cruise");
            assert!(back.forward().dot(back.vel.normalize()) > 0.9, "the board along the travel");
        }
    }
}
