//! A port checked against the game on the start host's memory: the start host (TRICKY_ELF and TRICKY_DISC, skipped
//! without them) run to the first call of a function (the front end's vf1, then its start, vf4); that memory then run by the game in the function runner and by
//! our port (through the start host's own answers) on a copy, every byte compared but the runner's stack.
//! With TRICKY_DISCOVER set, calls the list does not allow are let run and printed, to make the list.

use r5900::{Error, Runner};
use tricky_data::big::Files;
use tricky_data::disc::Disc;
use tricky_data::loc::LocFile;
use tricky_game::starthost::StartHost;

/// The start host's renderer's functions (`starthost` REND_BASE)
const REND_BASE: u32 = 0xf000_0000;
pub const SP: u32 = 0x01ff_0000; // the runner's stack top (r5900 `STACK_TOP`), set by `call`

/// The start host run to the first call of `f`; then `f` by the game (callees `allow`; `quiet` ones answered 0 and
/// doing nothing, as the start host's stand-ins do) and by `ours` on its memory
pub fn check(
    f: u32,
    allow: &[u32],
    quiet: &[u32],
    ours: impl FnOnce(&mut tricky_game::pf::Mem, &mut tricky_game::starthost::Env, &[u32]),
) {
    let Some(mut r) = Runner::from_env() else {
        return;
    };
    let (Ok(elf), Ok(disc)) = (std::env::var("TRICKY_ELF"), std::env::var("TRICKY_DISC")) else {
        return;
    };
    let elf = std::fs::read(elf).expect("TRICKY_ELF");
    let mut files = Files::new(Disc::open(&disc).expect("TRICKY_DISC"));
    let loc = files.load("data/lang/american.loc").ok().flatten().map(LocFile::new);
    let card = std::env::temp_dir().join(format!("tricky-game-check-{f:x}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&card);
    let mut h = StartHost::new(&elf, loc, Box::new(files), &card);
    h.env.trap = f;
    while !h.frame(0, 0) {}
    let fe = h.front_end();
    h.env.vcall(&mut h.m, fe, 0x10);
    if h.env.trapped.is_none() {
        // then the front end's start (vf4), until the call is made (what our side does after it may not hold yet)
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| h.env.vcall(&mut h.m, fe, 0x28)));
    }
    let _ = std::fs::remove_dir_all(&card);
    let (mut m, args) = h.env.trapped.take().expect("the call made");

    let ram = m.regions[0].1[..SP as usize].to_vec();
    r.step_limit = 50_000_000;
    r.allow(f);
    for &a in allow {
        r.allow(a);
    }
    for &a in quiet {
        r.stub(a, |c, _| c.set_gpr(2, 0));
    }
    // the start host's renderer (its table's functions at REND_BASE + slot + 4, none of the game's) answered as the
    // host answers it: the display 640 × 480, ready, and a shape made a texture the next index
    let made = std::rc::Rc::new(std::cell::Cell::new(h.textures().len() as u64));
    for off in (0..0x400u32).step_by(8) {
        let made = made.clone();
        r.stub(REND_BASE + off + 4, move |c, _| {
            let v = match off {
                0x58 => 640,
                0x60 => 480,
                0x70 | 0x78 => 1,
                0x150 => {
                    made.set(made.get() + 1);
                    made.get() - 1
                }
                _ => 0,
            };
            c.set_gpr(2, v)
        });
    }
    // TRICKY_WATCH=addr,..: at every allowed call the game's side makes, each watched word that changed since the
    // last, with the call and its caller (a debugging aid)
    let watch: Vec<u32> = std::env::var("TRICKY_WATCH")
        .map(|v| v.split(',').filter_map(|w| u32::from_str_radix(w.trim_start_matches("0x"), 16).ok()).collect())
        .unwrap_or_default();
    if !watch.is_empty() {
        let last = std::rc::Rc::new(std::cell::RefCell::new(vec![None::<u32>; watch.len()]));
        for &a in allow {
            let (watch, last) = (watch.clone(), last.clone());
            r.hook(a, move |c, mem| {
                for (k, &w) in watch.iter().enumerate() {
                    let v = mem.read_u32(w);
                    let mut l = last.borrow_mut();
                    if l[k] != Some(v) {
                        eprintln!("watch {w:#x} = {v:#x} at the call of {a:#x} from {:#x}", c.gpr(31) as u32);
                        l[k] = Some(v);
                    }
                }
                false
            });
        }
    }
    let discover = std::env::var_os("TRICKY_DISCOVER").is_some();
    let mut found = vec![];
    loop {
        r.mem.write(0, &ram).unwrap();
        for (k, &a) in args.iter().enumerate().take(8) {
            r.cpu.set_gpr(4 + k, a as u64);
        }
        match r.call(f) {
            Ok(()) => break,
            Err(Error::UnstubbedCall { target, .. }) if discover && found.len() < 500 => {
                found.push(target);
                r.allow(target);
            }
            Err(e) => panic!("the game's: {e}"),
        }
    }
    if discover {
        found.sort();
        eprintln!("allow also: {}", found.iter().map(|a| format!("{a:#x}")).collect::<Vec<_>>().join(", "));
    }
    let mut theirs = vec![0u8; SP as usize];
    r.mem.read(0, &mut theirs).unwrap();

    let before = h.env.unknown.len();
    ours(&mut m, &mut h.env, &args);
    let missed = h.env.unknown[before..].to_vec();
    let ours = &m.regions[0].1;
    let diffs: Vec<usize> = (0..(SP - 0x1_0000) as usize)
        .step_by(4)
        .filter(|&o| theirs[o..o + 4] != ours[o..o + 4])
        .collect();
    let w = |v: &[u8], o: usize| u32::from_le_bytes(v[o..o + 4].try_into().unwrap());
    for &o in diffs.iter().take(20) {
        eprintln!("{o:#x}: ours {:#x}, the game's {:#x}", w(ours, o), w(&theirs, o));
    }
    if let (Some(&d), true) = (diffs.first(), std::env::var_os("TRICKY_DUMP").is_some()) {
        for o in ((d & !0xf) - 0x100..(d & !0xf) + 0x40).step_by(16) {
            let row = |v: &[u8]| (0..4).map(|k| format!("{:08x}", w(v, o + 4 * k))).collect::<Vec<_>>().join(" ");
            eprintln!("{o:#x}: {} | {}", row(ours), row(&theirs));
        }
    }
    assert!(missed.is_empty(), "calls our side left unanswered: {missed:x?}");
    assert!(diffs.is_empty(), "{} words differ", diffs.len());
}
