//! The career saved to the memory card the way the front end saves it (board row E1k2d): the memory card manager
//! (`cMCOverlayManager` 0x1ce490.., its state machine `MemCardOp_Update` 0x1ceee0 / `MCOverlay_RunState` 0x1cf040,
//! [`crate::mcoverlay`]) run on the game's bytes over the virtual card ([`crate::libmc`]), with the front end's
//! overlay (`cFEStateMCOverlay`, its second table 0x3b1398) as its owner for the options' save (operation 1, the
//! save the start screen reads: `"BASLUS-20326-SET0001"`). The host ([`crate::starthost::Env`]) answers every call by
//! address with its port; the overlay's widgets are not made (the manager's message is kept instead) and the pad's
//! buttons are the caller's.
//!
//! The career is the app's: its bytes are put at `gCareer` (0x32b390) before the save starts.

use crate::pf::Mem;
use crate::starthost::{boot, Env, Files};
use crate::{fe_mcard, mcoverlay, memcard as mc, saveexit};

/// The overlay's size (`cFEStateMCOverlay`: the manager's 0x42c bytes, then the front end's up to +0x2c84)
const OVERLAY_SIZE: u32 = 0x2d00;

/// The manager's state when its operation has finished (`MemCardOp_IsDone` 0x1d21a0) and when it ended without the
/// card (`MemCardOp_IsFailed` 0x1d21b0)
pub const DONE: u32 = 1;
pub const FAILED: u32 = 0x21;

pub struct CardSave {
    pub m: Mem,
    pub env: Env,
    /// the overlay (`cFEStateMCOverlay`, the manager first)
    pub o: u32,
}

impl CardSave {
    /// The save started: the memory made from `elf` (the language's strings `loc` for the messages), the career's bytes (`Career`, from its start) at `gCareer`, the
    /// manager made (`cMCOverlayManager::cMCOverlayManager` 0x1ce490, its owner's table at +0x428), its card
    /// (`MemCardOp_Create` 0x1cee68), and `MemCardOp_StartSave` 0x1ce778 with operation 1 (the options)
    pub fn new(elf: &[u8], loc: Option<tricky_data::loc::LocFile>, files: Files, card: impl Into<std::path::PathBuf>, career: &[u8]) -> Self {
        let mut m = boot(elf);
        let mut env = Env::new(loc, files, card);
        for (k, b) in career.iter().enumerate() {
            m.w8(mc::G_CAREER + k as u32, *b);
        }
        let o = env.alloc(&mut m, OVERLAY_SIZE);
        mc::mc_overlay_manager_new(&mut m, &mut env, o);
        m.w32(o + 0x428, fe_mcard::SECOND_TABLE);
        env.manager = o;
        mc::memcard_op_create(&mut m, &mut env, o);
        let sp = env.stack(0x40);
        saveexit::start_save(&mut m, &mut env, sp, o, 1);
        CardSave { m, env, o }
    }

    /// One frame of the manager (`MemCardOp_Update` 0x1ceee0) with the buttons in its bits; its state after
    pub fn frame(&mut self, pad: u32) -> u32 {
        self.env.pad = pad;
        mcoverlay::update(&mut self.m, &mut self.env, self.o);
        self.state()
    }

    /// The manager's state (+0x54)
    pub fn state(&self) -> u32 {
        self.m.r32(self.o + 0x54)
    }

    /// Its result (`MemCardOp_GetResult` 0x1d21c0): 1 when the save was written
    pub fn result(&self) -> u32 {
        mc::memcard_op_get_result(&self.m, self.o)
    }

    /// Its message for the state, as the overlay would show it
    pub fn message(&self) -> &str {
        &self.env.message
    }
}

/// The states of a save that wait for the player: the slot chosen (7), a save there overwritten (9), the save's end
/// (0x13)
pub const ASKS: [u32; 3] = [7, 9, 0x13];

impl CardSave {
    /// The save run to its end (at most 3000 frames), accept (0x800) pressed on every state in [`ASKS`]: STANDIN, the
    /// player's answers, until the app shows the front end's card screen (row G9y4). The states it went through, and
    /// whether the save was written.
    pub fn run_confirmed(&mut self) -> (Vec<u32>, bool) {
        let mut seen = vec![self.state()];
        for _ in 0..3000 {
            let st = self.state();
            let st = self.frame(if ASKS.contains(&st) { 0x800 } else { 0 });
            if seen.last() != Some(&st) {
                seen.push(st);
            }
            if st == DONE || st == FAILED {
                break;
            }
        }
        let ok = self.state() == DONE && self.result() == 1;
        (seen, ok)
    }
}
