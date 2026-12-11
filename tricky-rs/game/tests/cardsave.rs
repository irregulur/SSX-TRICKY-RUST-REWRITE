//! The career saved to the virtual card the way the front end saves it (`tricky_game::cardsave`, board rows E1k2d,
//! E1k2e), on the game's bytes and the player's disc (TRICKY_ELF and TRICKY_DISC; skipped without them): the memory
//! card manager's state machine run frame-by-frame from `MemCardOp_StartSave` 0x1ce778 (the options, operation 1) to
//! done through `cFEStateMCOverlay` vf2 0x290de0 (`fe_mcard::pad_buttons`) and vf54 0x2917b0 (`CardScreen`), its
//! folder `BASLUS-20326-SET0001` made with its icon, the career's saved part written by `Career_SaveToCard` 0x1d2078;
//! then the start screen (`tricky_game::starthost`) reads it back.

use std::sync::Mutex;

use tricky_data::big::Files;
use tricky_data::disc::Disc;
use tricky_data::loc::LocFile;
use tricky_game::career::Career;
use tricky_game::cardsave::{dialog_button_specs, CardSave, CardViewKind, DONE, SPRITE_ACCEPT, SPRITE_BACK};
use tricky_game::starthost::StartHost;

/// Front-end key codes from `KeyRepeat` (`PadDevice_UpdateRepeat` 0x17a958): Cross (0x64), Start (0x0d), Triangle (0x62)
const KEY_CROSS: u32 = 0x64;
const KEY_START: u32 = 0x0d;
const KEY_TRIANGLE: u32 = 0x62;

fn sources() -> Option<(Vec<u8>, std::sync::Arc<Mutex<Files>>)> {
    let elf = std::fs::read(std::env::var("TRICKY_ELF").ok()?).expect("TRICKY_ELF");
    let disc = Disc::open(&std::env::var("TRICKY_DISC").ok()?).expect("TRICKY_DISC");
    let mut files = Files::new(disc);
    files.mount_game_archives().expect("the game's archives");
    Some((elf, std::sync::Arc::new(Mutex::new(files))))
}

fn loc(files: &std::sync::Arc<Mutex<Files>>) -> Option<LocFile> {
    files.lock().unwrap().load("data/lang/american.loc").ok().flatten().map(LocFile::new)
}

fn reader(files: &std::sync::Arc<Mutex<Files>>) -> tricky_game::starthost::Files {
    let f = files.clone();
    Box::new(move |p: &str| f.lock().unwrap().load(p).ok().flatten())
}

fn career(seed: usize) -> Career {
    let mut c = Career::default();
    for k in 8..0x200 {
        c.bytes[k] = (k * 13 + seed) as u8;
    }
    c.w32(0x16a4, 1);
    c
}

/// Step `s` until it leaves `from` or reaches a terminal state (at most `limit` frames), feeding `key` on the first
/// frame only (edge press, as `KeyRepeat` produces).
fn step_until_change(s: &mut CardSave, key: u32, seen: &mut Vec<u32>, limit: usize) -> u32 {
    let start = s.state();
    for i in 0..limit {
        let st = s.frame_key(if i == 0 { key } else { 0 });
        if seen.last() != Some(&st) {
            seen.push(st);
        }
        if st != start || s.is_done() {
            return st;
        }
    }
    s.state()
}

/// Step `s` with no input until it reaches `target` or finishes.
fn step_to(s: &mut CardSave, target: u32, seen: &mut Vec<u32>) {
    for _ in 0..1000 {
        if s.state() == target || s.is_done() {
            return;
        }
        let st = s.frame_key(0);
        if seen.last() != Some(&st) {
            seen.push(st);
        }
    }
    panic!("never reached state {target:#x} (at {:#x}, seen {seen:x?})", s.state());
}

#[test]
fn dialog_button_specs_match_fe_mcard_show_dialog() {
    // state 9 overwrite confirm: buttons 0xc0 => Yes (0x51, 0x1d6) + No (0x50, 0x188)
    assert_eq!(dialog_button_specs(9, 0xc0), vec![(SPRITE_ACCEPT, 0x1d6), (SPRITE_BACK, 0x188)]);
    // state 19 save complete: buttons 4 => Continue (0x51, 0x155)
    assert_eq!(dialog_button_specs(19, 4), vec![(SPRITE_ACCEPT, 0x155)]);
    // state 10 unformatted: buttons 0x22 => (0x50, 0x162) + (0x51, 0x154) (state 10 uses accept sprite on b2)
    assert_eq!(dialog_button_specs(10, 0x22), vec![(SPRITE_BACK, 0x162), (SPRITE_ACCEPT, 0x154)]);
    // state 4/5/22 yes/no: buttons 3 => (0x51, 0x1ba) + (0x50, 0x154)
    assert_eq!(dialog_button_specs(4, 3), vec![(SPRITE_ACCEPT, 0x1ba), (SPRITE_BACK, 0x154)]);
    // state 23 delete confirm: buttons 0xa => (0x51, 0x157) + (0x50, 0x154)
    assert_eq!(dialog_button_specs(23, 0xa), vec![(SPRITE_ACCEPT, 0x157), (SPRITE_BACK, 0x154)]);
}

#[test]
fn the_career_is_saved_and_the_start_screen_reads_it() {
    let Some((elf, files)) = sources() else { return };
    let dir = std::env::temp_dir().join(format!("tricky-cardsave-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut c = career(0);
    let image = c.save_image(None);

    let mut s = CardSave::new(&elf, loc(&files), reader(&files), &dir, &c.bytes);
    let mut seen = vec![s.state()];
    // Reach slot select (state 7) over frames with no input
    step_to(&mut s, 7, &mut seen);
    assert!(matches!(s.view().kind, CardViewKind::Slots { ref slots, .. } if !slots.is_empty()), "state 7 view: {:?}", s.view());
    // Player accepts slot (Cross) -> saving states -> save complete dialog (0x13)
    step_until_change(&mut s, KEY_CROSS, &mut seen, 100);
    step_to(&mut s, 0x13, &mut seen);
    assert!(
        matches!(s.view().kind, CardViewKind::Dialog { ref text, ref buttons } if !text.is_empty() && buttons.len() == 1),
        "state 0x13 view: {:?}",
        s.view()
    );
    // Player confirms save complete dialog (Cross) -> DONE
    step_until_change(&mut s, KEY_CROSS, &mut seen, 100);
    assert!(s.succeeded(), "the save did not finish: {seen:x?}");
    assert_eq!(seen, [0, 2, 3, 6, 7, 0xd, 0xf, 0x10, 0x11, 0x12, 0x13, DONE]);
    assert!(s.env.unknown.is_empty(), "calls not answered: {:x?}", s.env.unknown);
    let folder = dir.join("BASLUS-20326-SET0001");
    assert!(folder.join("icon.sys").exists() && folder.join("ssx1.ico").exists(), "the folder's icon");
    let written = std::fs::read(folder.join("BASLUS-20326-SET0001")).expect("the save's file");
    assert!(written == image, "the card holds other bytes than `Career::save_image`");

    // the start screen reads it
    let mut h = StartHost::new(&elf, loc(&files), reader(&files), &dir);
    let mut left = false;
    for _ in 0..3000 {
        if h.frame(0, 0) {
            left = true;
            break;
        }
    }
    assert!(left, "the start screen never left (state {:#x})", h.state());
    let got = h.loaded_career().expect("the start screen did not take the save");
    assert!(got[..0x27cc] == image[..0x27cc], "the career came back changed");

    // saved again over it: overwrite question (state 9) shown; Start ignored per `fe_mcard::pad_buttons` 0x290de0,
    // Back returns to state 7, then Cross overwrites and deletes the old file (0xe) first
    let mut c2 = career(7);
    let image2 = c2.save_image(None);
    let mut s = CardSave::new(&elf, loc(&files), reader(&files), &dir, &c2.bytes);
    let mut seen = vec![s.state()];
    step_to(&mut s, 7, &mut seen);
    step_until_change(&mut s, KEY_CROSS, &mut seen, 100);
    assert_eq!(s.state(), 9, "expected overwrite prompt state 9, got {:#x}", s.state());
    assert!(
        matches!(s.view().kind, CardViewKind::Dialog { ref text, ref buttons } if !text.is_empty() && buttons.len() == 2),
        "state 9 overwrite dialog view: {:?}",
        s.view()
    );
    // Start (0x0d) must NOT confirm overwrite in state 9 (`cFEStateMCOverlay` vf2 0x290de0)
    assert_eq!(s.frame_key(KEY_START), 9);
    assert_eq!(s.frame_key(0), 9);
    // Triangle (Back) cancels overwrite and returns to slot list (state 7)
    assert_eq!(step_until_change(&mut s, KEY_TRIANGLE, &mut seen, 10), 7);
    // Accept slot again -> state 9 -> Cross confirms overwrite -> 0xd, 0xe, ... -> 0x13 -> DONE
    assert_eq!(step_until_change(&mut s, KEY_CROSS, &mut seen, 100), 9);
    step_until_change(&mut s, KEY_CROSS, &mut seen, 100);
    step_to(&mut s, 0x13, &mut seen);
    step_until_change(&mut s, KEY_CROSS, &mut seen, 100);
    assert!(s.succeeded(), "the second save did not finish: {seen:x?}");
    assert_eq!(seen, [0, 2, 3, 6, 7, 9, 7, 9, 0xd, 0xe, 0xf, 0x10, 0x11, 0x12, 0x13, DONE]);
    assert!(s.env.unknown.is_empty(), "calls not answered: {:x?}", s.env.unknown);
    let written = std::fs::read(folder.join("BASLUS-20326-SET0001")).expect("the save's file");
    assert!(written == image2, "the second save was not written over the first");
    let _ = std::fs::remove_dir_all(&dir);
}
