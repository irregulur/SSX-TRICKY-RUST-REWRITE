//! The career saved to the virtual card the way the front end saves it (`tricky_game::cardsave`, board row E1k2d),
//! on the game's bytes and the player's disc (TRICKY_ELF and TRICKY_DISC; skipped without them): the memory card
//! manager's state machine run from `MemCardOp_StartSave` 0x1ce778 (the options, operation 1) to done, its folder
//! `BASLUS-20326-SET0001` made with its icon, the career's saved part written by `Career_SaveToCard` 0x1d2078; then
//! the start screen (`tricky_game::starthost`) reads it back.

use std::sync::Mutex;

use tricky_data::big::Files;
use tricky_data::disc::Disc;
use tricky_data::loc::LocFile;
use tricky_game::career::Career;
use tricky_game::cardsave::{CardSave, DONE};
use tricky_game::starthost::StartHost;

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

fn reader(files: &std::sync::Arc<Mutex<Files>>) -> Box<dyn FnMut(&str) -> Option<Vec<u8>> + Send + Sync> {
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

#[test]
fn the_career_is_saved_and_the_start_screen_reads_it() {
    let Some((elf, files)) = sources() else { return };
    let dir = std::env::temp_dir().join(format!("tricky-cardsave-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut c = career(0);
    let image = c.save_image(None);

    let mut s = CardSave::new(&elf, loc(&files), reader(&files), &dir, &c.bytes);
    let (seen, ok) = s.run_confirmed();
    eprintln!("first save: {seen:x?}");
    assert!(ok, "the save did not finish: {seen:x?}");
    // checking the card, reading it, the slot (7), saving (0xd..0x12), its end (0x13), done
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

    // saved again over it: the same folder, the new bytes
    let mut c2 = career(7);
    let image2 = c2.save_image(None);
    let mut s = CardSave::new(&elf, loc(&files), reader(&files), &dir, &c2.bytes);
    let (seen, ok) = s.run_confirmed();
    eprintln!("second save: {seen:x?}");
    assert!(ok, "the second save did not finish: {seen:x?}");
    // the same, with the overwrite asked (9) and the old file deleted (0xe)
    assert_eq!(seen, [0, 2, 3, 6, 7, 9, 0xd, 0xe, 0xf, 0x10, 0x11, 0x12, 0x13, DONE]);
    assert!(s.env.unknown.is_empty(), "calls not answered: {:x?}", s.env.unknown);
    let written = std::fs::read(folder.join("BASLUS-20326-SET0001")).expect("the save's file");
    assert!(written == image2, "the second save was not written over the first");
    let _ = std::fs::remove_dir_all(&dir);
}
