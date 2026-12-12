//! The button cheats (board row E10): `cCheatCodes::Update` 0x26cf60 on each front-end player (`cFE3D` vf5
//! 0x265398 calls it every frame), with `FEPlayer_IsPadConnected` 0x26cef8, `FE_RumblePad` 0x26d1c8,
//! `CheatCode_Matches` 0x26cdc8 and `Career_ToggleCharacterCheat` 0x16a998. Hold L1 and R1 and press twelve
//! buttons; let go and the twelve are compared with the codes. Checked in the function runner (`tests/cheats.rs`).

use crate::controls::{CIRCLE, DPAD_DOWN, DPAD_LEFT, DPAD_RIGHT, DPAD_UP, LSHIFT, RSHIFT, SQUARE, TRIANGLE, X};
use crate::fe3dstate::FeEnv;
use crate::pf::Mem;

const R: u32 = DPAD_RIGHT;
const D: u32 = DPAD_DOWN;
const L: u32 = DPAD_LEFT;
const U: u32 = DPAD_UP;
const T: u32 = TRIANGLE;
const C: u32 = CIRCLE;
const S: u32 = SQUARE;

/// The codes (0x347e60, 0x347e90, 0x347ec0: twelve button words each)
pub const UNLOCK_EVERYTHING: [u32; 12] = [X, T, R, C, S, D, T, S, L, C, X, U];
pub const MAX_ATTRIBUTES: [u32; 12] = [T, T, R, T, T, D, X, X, L, X, X, U];
pub const MALLORA: [u32; 12] = [X, X, R, C, C, D, T, T, L, S, S, U];
/// The character codes (0x347ef0, one of them), each toggling its `gCheat_Character` word (0x3352b8)
pub const CHARACTERS: [[u32; 12]; 1] = [[X, X, R, X, X, D, X, X, L, X, X, U]];

/// The chord held while entering a code (L1 + R1)
pub const CHORD: u32 = LSHIFT | RSHIFT;

/// The cheats' switches: `gCheat_UnlockEverything` 0x3352a0, `gCheat_MaxAttrib` 0x3352ac, `gCheat_Mallora`
/// 0x3352b0, `gCheat_Character` 0x3352b8.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cheats {
    pub unlock_everything: u32,
    pub max_attrib: u32,
    pub mallora: u32,
    pub character: [u32; 1],
}

impl Cheats {
    /// The switches in the game's memory
    pub fn read(m: &crate::pf::Mem) -> Cheats {
        Cheats {
            unlock_everything: m.r32(0x3352a0),
            max_attrib: m.r32(0x3352ac),
            mallora: m.r32(0x3352b0),
            character: [m.r32(0x3352b8)],
        }
    }
}

/// A front-end player as the cheats read it: +0 this frame's input word (the device's +0x2c), +4..+0x33 the twelve
/// buttons entered, +0x34 how many (a byte), +0x38 whether codes are taken, +0x40 the device, +0x48 / +0x4c the
/// rumble (on, strength).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FePlayer {
    pub input: u32,
    pub entered: [u32; 12],
    pub count: u8,
    pub takes_codes: u32,
    pub device: u32,
    pub rumble: u32,
    pub rumble_strength: u32,
}

/// The pad device as the cheats read it: +4 connected, +0xc last frame's buttons, +0x10 this frame's, +0x2c the
/// input word.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CheatPad {
    pub connected: u32,
    pub prev: u32,
    pub buttons: u32,
    pub input: u32,
}

pub trait CheatEnv {
    /// `Input_GetDevice`(gApp+0x24, device)
    fn pad(&self, device: u32) -> CheatPad;
    /// the device's virtuals +0x34(1) and +0x24(1, strength): the rumble
    fn rumble_on(&mut self, device: u32);
    fn rumble(&mut self, device: u32, strength: u32);
    /// the front end's sound object (gApp+0x734 → +0xa4), its virtual +0x54(3): the cheat sound
    fn cheat_sound(&mut self);
}

impl FePlayer {
    /// `FE_RumblePad` 0x26d1c8
    pub fn rumble(&self, env: &mut impl CheatEnv) {
        if self.rumble != 0 {
            env.rumble_on(self.device);
            env.rumble(self.device, self.rumble_strength);
        }
    }

    /// `cCheatCodes::Update` 0x26cf60: with the pad connected, the input word kept (a rumble when it is set). While
    /// codes are taken: holding the chord, each new press (besides the chord) is entered; a thirteenth starts again
    /// from the first; the input word is cleared. Let go after exactly twelve: the first code that matches toggles
    /// its switch (a character code clears the others) and plays the sound; the count starts again either way.
    pub fn update_cheats(&mut self, cheats: &mut Cheats, env: &mut impl CheatEnv) {
        let pad = env.pad(self.device);
        if pad.connected == 0 {
            return;
        }
        self.input = pad.input;
        if self.input != 0 {
            self.rumble(env);
        }
        if self.takes_codes == 0 {
            return;
        }
        if pad.buttons & CHORD == CHORD {
            let new = pad.buttons & !pad.prev & 0xffff_f9ff;
            if new != 0 {
                let mut c = self.count;
                if c == 12 {
                    self.count = 0;
                    c = 0;
                }
                self.count = c.wrapping_add(1);
                self.entered[c as usize] = new;
            }
            self.input = 0;
        } else if self.count == 12 {
            let mut hit = true;
            if self.entered == UNLOCK_EVERYTHING {
                cheats.unlock_everything ^= 1;
            } else if self.entered == MAX_ATTRIBUTES {
                cheats.max_attrib ^= 1;
            } else if self.entered == MALLORA {
                cheats.mallora ^= 1;
            } else if let Some(i) = CHARACTERS.iter().position(|c| *c == self.entered) {
                // `Career_ToggleCharacterCheat` 0x16a998: this one toggled, the others off
                cheats.character[i] ^= 1;
                for (k, c) in cheats.character.iter_mut().enumerate() {
                    if k != i {
                        *c = 0;
                    }
                }
            } else {
                hit = false;
            }
            if hit {
                env.cheat_sound();
            }
            self.count = 0;
        } else {
            self.count = 0;
        }
    }
}

/// `FEPlayer_IsPadConnected` 0x26cef8, `Input_GetDevice` 0x17a830 (gApp+0x24, the device), `FE_RumblePad` 0x26d1c8
pub const PAD_CONNECTED: u32 = 0x26cef8;
pub const INPUT_DEVICE: u32 = 0x17a830;
pub const RUMBLE_PAD: u32 = 0x26d1c8;
const GAPP: u32 = 0x337c58;

/// A virtual of `obj` through the table at `obj + at` (the adjust at `off`, the function at `off + 4`)
fn vcall_at(m: &mut Mem, e: &mut dyn FeEnv, obj: u32, at: u32, off: u32, args: &[u32]) -> u32 {
    let vt = m.r32(obj.wrapping_add(at));
    let this = obj.wrapping_add(m.r16(vt + off) as i16 as i32 as u32);
    let f = m.r32(vt + off + 4);
    let mut a = vec![this];
    a.extend_from_slice(args);
    e.call(m, f, &a)
}

fn device(m: &mut Mem, e: &mut dyn FeEnv, p: u32) -> u32 {
    let input = m.r32(m.r32(GAPP) + 0x24);
    e.call(m, INPUT_DEVICE, &[input, m.r32(p + 0x40)])
}

/// `FE_RumblePad` 0x26d1c8(p) on the game's memory ([`FePlayer::rumble`]): with the rumble on (+0x48), the device's
/// virtuals (its table at +0x38) +0x30(1) and +0x20(1, the strength +0x4c)
pub fn rumble_on_mem(m: &mut Mem, e: &mut dyn FeEnv, p: u32) {
    if m.r32(p + 0x48) != 0 {
        let d = device(m, e, p);
        vcall_at(m, e, d, 0x38, 0x30, &[1]);
        let d = device(m, e, p);
        let s = m.r32(p + 0x4c);
        vcall_at(m, e, d, 0x38, 0x20, &[1, s]);
    }
}

/// `cCheatCodes::Update` 0x26cf60(p) on the game's memory ([`FePlayer::update_cheats`] on the player at `p` and the
/// switches at 0x3352a0..): the pad asked (`FEPlayer_IsPadConnected`, the device by `Input_GetDevice`), the rumble
/// by `FE_RumblePad`, the cheat sound the front end's sound object's (gApp+0x734 → +0xa4, its table at +0) +0x50(3)
pub fn update_on(m: &mut Mem, e: &mut dyn FeEnv, p: u32) {
    if e.call(m, PAD_CONNECTED, &[p]) == 0 {
        return;
    }
    let d = device(m, e, p);
    let pad = CheatPad { connected: 1, prev: m.r32(d + 0xc), buttons: m.r32(d + 0x10), input: m.r32(d + 0x2c) };
    let mut player = FePlayer {
        input: m.r32(p),
        entered: std::array::from_fn(|k| m.r32(p + 4 + 4 * k as u32)),
        count: m.r8(p + 0x34),
        takes_codes: m.r32(p + 0x38),
        device: m.r32(p + 0x40),
        rumble: m.r32(p + 0x48),
        rumble_strength: m.r32(p + 0x4c),
    };
    let mut cheats = Cheats::read(m);
    struct On {
        pad: CheatPad,
        rumbled: bool,
        sound: bool,
    }
    impl CheatEnv for On {
        fn pad(&self, _: u32) -> CheatPad {
            self.pad
        }
        fn rumble_on(&mut self, _: u32) {
            self.rumbled = true;
        }
        fn rumble(&mut self, _: u32, _: u32) {}
        fn cheat_sound(&mut self) {
            self.sound = true;
        }
    }
    let mut on = On { pad, rumbled: false, sound: false };
    player.update_cheats(&mut cheats, &mut on);
    // the rumble comes before any code is taken, the sound after the switches
    if on.rumbled {
        e.call(m, RUMBLE_PAD, &[p]);
    }
    m.w32(p, player.input);
    for (k, v) in player.entered.iter().enumerate() {
        m.w32(p + 4 + 4 * k as u32, *v);
    }
    m.w8(p + 0x34, player.count);
    m.w32(0x3352a0, cheats.unlock_everything);
    m.w32(0x3352ac, cheats.max_attrib);
    m.w32(0x3352b0, cheats.mallora);
    m.w32(0x3352b8, cheats.character[0]);
    if on.sound {
        let s = m.r32(m.r32(m.r32(GAPP) + 0x734) + 0xa4);
        vcall_at(m, e, s, 0, 0x50, &[3]);
    }
}
