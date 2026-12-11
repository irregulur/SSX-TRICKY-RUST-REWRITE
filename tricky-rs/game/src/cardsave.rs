//! The career saved to the memory card the way the front end saves it (board rows E1k2d, E1k2e): the memory card
//! manager (`cMCOverlayManager` 0x1ce490.., its state machine `MemCardOp_Update` 0x1ceee0 / `MCOverlay_RunState`
//! 0x1cf040, [`crate::mcoverlay`]) run on the game's bytes over the virtual card ([`crate::libmc`]), with the front
//! end's overlay (`cFEStateMCOverlay`, its second table 0x3b1398, [`crate::fe_mcard`]) as its owner for the options'
//! save (operation 1, the save the start screen reads: `"BASLUS-20326-SET0001"`). The host
//! ([`crate::starthost::Env`]) answers every call by address with its port, runs `cFEStateMCOverlay` vf2 0x290de0
//! (`fe_mcard::pad_buttons`) for input, and captures the overlay's screen state (`cFEStateMCOverlay` vf54 0x2917b0,
//! `FEMemCard_ShowDialog` 0x291e00, `FEMemCard_ShowPrompt` 0x292638) into [`CardScreen`] so the app can show the
//! questions and step the save across frames.
//!
//! The career is the app's: its bytes are put at `gCareer` (0x32b390) before the save starts.

use crate::fe3dstate::GAPP;
use crate::pf::Mem;
use crate::starthost::{boot, Env, Files};
use crate::{fe_mcard, mcoverlay, memcard as mc, saveexit};

/// The overlay's size (`cFEStateMCOverlay`: the manager's 0x42c bytes, then the front end's up to +0x2c84)
const OVERLAY_SIZE: u32 = 0x2d00;

/// The manager's state when its operation has finished (`MemCardOp_IsDone` 0x1d21a0) and when it ended without the
/// card (`MemCardOp_IsFailed` 0x1d21b0)
pub const DONE: u32 = 1;
pub const FAILED: u32 = 0x21;

/// PS2 button sprite ids used by `FEMemCard_ShowDialog` 0x291e00 (`0x51` = Cross/accept, `0x50` = Triangle/back)
pub const SPRITE_ACCEPT: u32 = 0x51;
pub const SPRITE_BACK: u32 = 0x50;

/// One dialog button produced by `FEMemCard_ShowDialog` 0x291e00
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardButton {
    /// PS2 button icon sprite id (`SPRITE_ACCEPT` 0x51 or `SPRITE_BACK` 0x50)
    pub sprite: u32,
    /// Localized button label from `AMERICAN.LOC`
    pub label: String,
}

/// What `cFEStateMCOverlay` vf54 0x2917b0 shows for the current manager state (`o + 0x54`)
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum CardViewKind {
    #[default]
    Hidden,
    /// Status/progress message (`FEMemCard_ShowMessage` 0x292810) with optional prompt (`FEMemCard_ShowPrompt`
    /// 0x292638) and card header/detail (`FEMemCard_LayoutMessage` 0x292e70)
    Message {
        header: String,
        detail: String,
        text: String,
        prompt: Option<String>,
    },
    /// Slot selection list (states 7 and 28 in `cFEStateMCOverlay` vf54 0x2917b0)
    Slots {
        header: String,
        detail: String,
        slots: Vec<String>,
        selected: usize,
        accept: String,
        back: String,
    },
    /// Modal dialog (`FEMemCard_ShowDialog` 0x291e00 / `FEMemCard_ShowLocDialog` 0x291da8) with 1 or 2 buttons
    Dialog {
        text: String,
        buttons: Vec<CardButton>,
    },
}

/// Snapshot of `cFEStateMCOverlay` (table 0x3b1398) for the app's UI
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardScreen {
    pub state: u32,
    pub title: String,
    pub kind: CardViewKind,
}

/// Decode `FEMemCard_ShowDialog` 0x291e00's button bitmask into `(sprite, loc_id)` pairs in the exact order of
/// `fe_mcard::show_dialog`.
pub fn dialog_button_specs(state: u32, buttons: u32) -> Vec<(u32, u32)> {
    let mut b1: Option<(u32, u32)> = None;
    let mut b2: Option<(u32, u32)> = None;
    for (bit, sprite, s) in [
        (0x10u32, SPRITE_ACCEPT, 0x155u32),
        (1, SPRITE_ACCEPT, 0x1ba),
        (4, SPRITE_ACCEPT, 0x155),
        (8, SPRITE_ACCEPT, 0x157),
        (0x20, SPRITE_BACK, 0x162),
        (0x40, SPRITE_ACCEPT, 0x1d6),
    ] {
        if buttons & bit != 0 {
            b1 = Some((sprite, s));
        }
    }
    if buttons & 2 != 0 {
        if b1.is_none() {
            b1 = Some((SPRITE_BACK, 0x154));
        } else {
            let sprite = if state == 10 { SPRITE_ACCEPT } else { SPRITE_BACK };
            b2 = Some((sprite, 0x154));
        }
    }
    if buttons & 0x80 != 0 {
        b2 = Some((SPRITE_BACK, 0x188));
    }
    let mut out = Vec::new();
    if let Some(b) = b1 {
        out.push(b);
    }
    if let Some(b) = b2 {
        out.push(b);
    }
    out
}

/// Build the [`CardScreen`] matching `cFEStateMCOverlay` vf54 0x2917b0 (`fe_mcard::on_state`) after `MGR_STEP` has
/// updated `o + 0x54`.
pub(crate) fn build_screen(m: &mut Mem, env: &mut Env, o: u32) -> CardScreen {
    let state = m.r32(o + 0x54);
    let op = m.r32(o);
    let title_id = if m.r32(o + 8) == 1 {
        0xdd5
    } else if op == 0 {
        0xdd7
    } else {
        0xdd6
    };
    let title = env.loc_text(title_id);
    let msg = env.read_manager_message(m, o);
    let card = m.r32(o + 0x224);

    let dialog = |env: &Env, text: String, buttons: u32| -> CardViewKind {
        let buttons = dialog_button_specs(state, buttons)
            .into_iter()
            .map(|(sprite, id)| CardButton { sprite, label: env.loc_text(id) })
            .collect();
        CardViewKind::Dialog { text, buttons }
    };

    let read_header_detail = |m: &mut Mem, env: &mut Env| -> (String, String) {
        let k = m.r32(o + 0x21c);
        let header = env.read_card_wide(m, card, 0x1e0, &[k, 0, 0x80], 1);
        let detail = env.read_card_wide(m, card, 0x1b0, &[0], 0);
        (header, detail)
    };

    let read_prompt = |m: &mut Mem, env: &mut Env| -> String {
        let id = if env.card_vcall(m, card, 0x1a0, &[]) != 0 { 0x15e } else { 0xdeb };
        env.loc_text(id)
    };

    let kind = match state {
        0 | 1 => CardViewKind::Hidden,
        2 | 3 | 6 => {
            let (header, detail) = if state == 6 {
                (String::new(), String::new())
            } else {
                read_header_detail(m, env)
            };
            CardViewKind::Message { header, detail, text: msg, prompt: None }
        }
        4 | 5 | 22 => dialog(env, msg, 3),
        7 | 28 => {
            let mut slots = Vec::new();
            for i in 0..4u32 {
                let used = state == 0x1c && env.card_vcall(m, card, 0x1c0, &[i]) != 0;
                let line = if used {
                    env.loc_text(0x15f)
                } else {
                    env.read_card_wide(m, card, 0x70, &[i, 0], 1)
                };
                slots.push(line);
                if op != 0 {
                    break;
                }
            }
            let (header, detail) = read_header_detail(m, env);
            let selected = m.r32(o + 0x38) as usize;
            let accept = env.loc_text(0x155);
            let back = env.loc_text(0x154);
            CardViewKind::Slots { header, detail, slots, selected, accept, back }
        }
        9 => dialog(env, msg, 0xc0),
        10 => dialog(env, msg, 0x22),
        11 | 24 | 25 | 13..=18 | 29..=32 => {
            let prompt = Some(read_prompt(m, env));
            CardViewKind::Message { header: String::new(), detail: String::new(), text: msg, prompt }
        }
        12 | 20 | 27 | 34 => dialog(env, msg, 0x10),
        19 => dialog(env, env.loc_text(0x1bf), 4),
        21 => dialog(env, msg, 4),
        23 => dialog(env, msg, 0xa),
        26 => dialog(env, env.loc_text(0x158), 0x10),
        33 => {
            if op != 0 {
                dialog(env, env.loc_text(0x173), 0x10)
            } else {
                CardViewKind::Hidden
            }
        }
        _ => CardViewKind::Hidden,
    };

    CardScreen { state, title, kind }
}

pub struct CardSave {
    pub m: Mem,
    pub env: Env,
    /// the overlay (`cFEStateMCOverlay`, the manager first)
    pub o: u32,
    /// player 1 key-event word (`fe + 0x74` -> `p1`) read by `cFEStateMCOverlay` vf2 0x290de0 (`fe_mcard::pad_buttons`)
    p1: u32,
}

impl CardSave {
    /// The save started: the memory made from `elf` (the language's strings `loc` for the messages), the career's
    /// bytes (`Career`, from its start) at `gCareer`, the manager made (`cMCOverlayManager::cMCOverlayManager`
    /// 0x1ce490, its owner's table at +0x428), its card (`MemCardOp_Create` 0x1cee68), the front-end pad slots at
    /// `gApp+0x734` (`+0x74` / `+0x78`) for `cFEStateMCOverlay` vf2 0x290de0, and `MemCardOp_StartSave` 0x1ce778
    /// with operation 1 (the options)
    pub fn new(elf: &[u8], loc: Option<tricky_data::loc::LocFile>, files: Files, card: impl Into<std::path::PathBuf>, career: &[u8]) -> Self {
        let mut m = boot(elf);
        let mut env = Env::new(loc, files, card);
        for (k, b) in career.iter().enumerate() {
            m.w8(mc::G_CAREER + k as u32, *b);
        }
        // Minimal front-end pad pointers (`gApp+0x734` -> `fe`, `fe+0x74` -> `p1`, `fe+0x78` -> `p2`) so
        // `cFEStateMCOverlay` vf2 0x290de0 (`fe_mcard::pad_buttons`) runs directly on the game's memory.
        let app = m.r32(GAPP);
        let fe = env.alloc(&mut m, 0x80);
        let p1 = env.alloc(&mut m, 0x10);
        let p2 = env.alloc(&mut m, 0x10);
        m.w32(app + 0x734, fe);
        m.w32(fe + 0x74, p1);
        m.w32(fe + 0x78, p2);

        let o = env.alloc(&mut m, OVERLAY_SIZE);
        mc::mc_overlay_manager_new(&mut m, &mut env, o);
        m.w32(o + 0x428, fe_mcard::SECOND_TABLE);
        env.manager = o;
        mc::memcard_op_create(&mut m, &mut env, o);
        let sp = env.stack(0x40);
        saveexit::start_save(&mut m, &mut env, sp, o, 1);
        CardSave { m, env, o, p1 }
    }

    /// One frame of the manager (`MemCardOp_Update` 0x1ceee0) with a front-end key code from `KeyRepeat::update`
    /// (`PadDevice_UpdateRepeat` 0x17a958: `0x64` Cross, `0x0d` Start, `0x62` Triangle, `0x1b` Select/Esc,
    /// `0x63` Square, `0x4800` Up, `0x5000` Down, or `0`), translated by `cFEStateMCOverlay` vf2 0x290de0
    /// (`fe_mcard::pad_buttons`). Returns the manager's state after the frame.
    pub fn frame_key(&mut self, key: u32) -> u32 {
        self.m.w32(self.p1, key);
        self.env.pad = 0;
        mcoverlay::update(&mut self.m, &mut self.env, self.o);
        self.state()
    }

    /// One frame of the manager (`MemCardOp_Update` 0x1ceee0) with raw manager button bits (0x800 accept, 0x20 back,
    /// 0x20001 up, 0x40002 down); its state after
    pub fn frame(&mut self, pad: u32) -> u32 {
        self.m.w32(self.p1, 0);
        self.env.pad = pad;
        mcoverlay::update(&mut self.m, &mut self.env, self.o);
        self.state()
    }

    /// The manager's state (+0x54)
    pub fn state(&self) -> u32 {
        self.m.r32(self.o + 0x54)
    }

    /// Whether the save operation has reached a terminal state (`DONE` or `FAILED`)
    pub fn is_done(&self) -> bool {
        let st = self.state();
        st == DONE || st == FAILED
    }

    /// Its result (`MemCardOp_GetResult` 0x1d21c0): 1 when the save was written
    pub fn result(&self) -> u32 {
        mc::memcard_op_get_result(&self.m, self.o)
    }

    /// Whether the save completed and wrote the file
    pub fn succeeded(&self) -> bool {
        self.state() == DONE && self.result() == 1
    }

    /// Its message for the state, as the overlay would show it
    pub fn message(&self) -> &str {
        &self.env.message
    }

    /// Current screen snapshot built from `cFEStateMCOverlay` vf54 0x2917b0
    pub fn view(&self) -> &CardScreen {
        &self.env.card_screen
    }
}
