//! The start-up films and the attract film in the app (row E1k1), played by [`crate::movie`]:
//!
//! - `cFE3D` vf4 0x2637a0, the front end's start: on the career's first start (+0x3260 1: `Career_InitNewGame`
//!   0x1617a0 at the app's start, and `cFE3D::cFE3D` 0x263280 when the app's stage 1 makes the front end) two video
//!   screens are made, `data/video/eabig.mpc` (0x3a8d60, its word 0: no skip; pushed) and `data/video/ssxintro.mpc`
//!   (0x3a8d48, its word 1; the next screen after the first), then the title (0x3471fc); +0x3260 becomes 2, so the
//!   front end made again after a race (its stage 2, `cFE3D(.., 0)`) plays neither.
//! - `cFE3D` vf5 0x265398, the front end's frame: when no film plays, a key from either pad (the front-end player's
//!   +0, the device's key from `PadDevice_UpdateRepeat` 0x17a958) clears the idle count (+0xf4); otherwise, while the
//!   top screen's kind (+0x70) is 0, the title's (`cFE3DStateTitle`), the count goes up a frame, and at 0xe11 the
//!   attract film (`ssxintro.mpc` again, word 1, no next screen) is pushed. The film screen's `Deactivate` clears
//!   the count.
//! - `cPS2VideoPlayer` vf2 0x2ba9f8, the skip: while the player's word (+0xc) is set, each input frame a key of 0xd
//!   (start) or 0x64 (X, no shoulder held) on either device finishes the film (+8 1).

use bevy::prelude::*;
use tricky_game::controls::PadDevice;
use tricky_game::fe_flow::Screen as FeScreen;
use tricky_game::input::KeyRepeat;

use crate::movie::MoviePlayer;
use crate::{padhost, ui, GameTick};

/// The films' names (0x3a8d60, 0x3a8d48)
pub const EABIG: &str = "DATA/VIDEO/EABIG.MPC";
pub const SSXINTRO: &str = "DATA/VIDEO/SSXINTRO.MPC";
/// The idle frames on the title before the attract film (`cFE3D` vf5 0x265398)
pub const ATTRACT_FRAMES: u32 = 0xe11;
/// The keys that skip a film (`cPS2VideoPlayer` vf2 0x2ba9f8): start, and X with no shoulder held
pub const SKIP_KEYS: [u32; 2] = [0xd, 0x64];

#[derive(Resource, Default)]
pub struct Boot {
    /// the video screens still to play, each with its word (whether it may be skipped)
    queue: Vec<(&'static str, bool)>,
    /// the film playing and its word
    film: Option<bool>,
    /// the app's first module still runs (the start screen, [`crate::startscreen`]): the front end, and its films,
    /// come after it
    pub held: bool,
    /// the front end's idle frames (+0xf4)
    pub idle: u32,
    /// the first pad's device and its key repeat (`Ps2Pad::play` 0x17b278, `PadDevice_UpdateRepeat` 0x17a958)
    dev: PadDevice,
    keys: KeyRepeat,
}

impl Boot {
    /// Whether a film of ours is up: the menus take no input under it
    pub fn showing(&self) -> bool { self.held || self.film.is_some() || !self.queue.is_empty() }
    /// The start screen has left and the app's stage 1 made the front end: the films go on, or (the career's
    /// +0x3260 not 1: not its first start) are dropped, as `cFE3D` vf4 0x2637a0 makes them only then
    pub fn release(&mut self, first_start: bool) {
        self.held = false;
        if !first_start {
            self.queue.clear();
        }
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Boot>().add_systems(Startup, start).add_systems(Update, boot.after(ui::menus));
}

/// The front end's first start: the two boot films queued, the logo's first (the app opens on the menus, its stage
/// 1's front end). STANDIN: `TRICKY_NOBOOT=1` leaves them out (ours, for quick runs); `TRICKY_MOVIE` plays its own.
fn start(mut boot: ResMut<Boot>, game: Res<ui::Game>) {
    let ours = std::env::var("TRICKY_NOBOOT").is_ok_and(|v| v != "0") || std::env::var("TRICKY_MOVIE").is_ok();
    if game.screen == ui::Screen::Menu && std::env::var("TRICKY_DISC").is_ok() && !ours {
        boot.queue = vec![(EABIG, false), (SSXINTRO, true)];
    }
}

/// Each game tick: the pad's key, the film's skip, the next film, and the title's idle count.
fn boot(
    tick: Res<GameTick>, keys: Res<ButtonInput<KeyCode>>, pads: Query<&Gamepad>, game: Res<ui::Game>,
    mut boot: ResMut<Boot>, mut player: ResMut<MoviePlayer>, mut images: ResMut<Assets<Image>>,
) {
    let boot = &mut *boot;
    if boot.held {
        return;
    }
    // a film that ended (or was stopped) leaves its screen: the stack pops, the next screen comes
    if boot.film.is_some() && !player.is_playing() {
        boot.film = None;
        boot.idle = 0;
    }
    for _ in 0..tick.n {
        let rec = padhost::bevy_to_record(&keys, pads.iter().next(), false);
        let sticks = rec.sticks.map(|s| s as u8);
        boot.dev.read(rec.buttons, Some(sticks));
        boot.keys.update(boot.dev.buttons);
        let key = boot.keys.key;
        match boot.film {
            Some(skip) => {
                if skip && SKIP_KEYS.contains(&key) {
                    println!("film: skipped");
                    player.stop();
                    boot.film = None;
                    boot.idle = 0;
                }
            }
            None => {
                if key != 0 {
                    boot.idle = 0;
                } else if game.screen == ui::Screen::Menu && game.flow.screen() == FeScreen::Title && boot.queue.is_empty() {
                    boot.idle += 1;
                    if boot.idle >= ATTRACT_FRAMES {
                        boot.queue.push((SSXINTRO, true));
                    }
                }
            }
        }
        if boot.film.is_none() && !boot.queue.is_empty() {
            let (name, skip) = boot.queue.remove(0);
            // the skip is the game's (above), not the player's own
            if player.play(name, false, &mut images) {
                println!("film: {name}{}", if skip { " (skippable)" } else { "" });
                boot.film = Some(skip);
            }
        }
    }
}
