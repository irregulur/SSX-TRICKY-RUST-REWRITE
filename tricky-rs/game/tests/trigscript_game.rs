//! The front end's start script (`World_RunScript` 0x13bad8, board row E1k2g2g) against the game: the start host
//! (`tricky_game::starthost`, on the game's bytes and the player's disc: TRICKY_ELF and TRICKY_DISC, skipped
//! without them) run to its first call of 0x13bad8; the game's memory then run by the game in the function runner
//! and by `trigscript` on a copy (the threads, the texture flips and the emitters made, `Rand_Fx` drawn, the
//! threads deleted): every byte compared but the runner's stack.

use r5900::Runner;
use tricky_data::big::Files;
use tricky_data::disc::Disc;
use tricky_data::loc::LocFile;
use tricky_game::pf::Mem;
use tricky_game::starthost::StartHost;
use tricky_game::trigscript as ts;

const SP: u32 = 0x01ff_0000; // the runner's stack top (r5900 `STACK_TOP`), set by `call`

/// Our side's calls: only the ports here, the frees the block pool's
struct Ours;

impl ts::TrigEnv for Ours {
    fn call(&mut self, m: &mut Mem, f: u32, a: &[u32], fl: &[f32]) -> u32 {
        ts::answer(m, self, f, a, fl).unwrap_or_else(|| panic!("unanswered {f:#x}"))
    }
}

impl tricky_game::bxlist::NodeEnv for Ours {
    fn virtual_call(&mut self, m: &mut Mem, func: u32, this: u32, args: &[u32]) -> u32 {
        let mut a = vec![this];
        a.extend_from_slice(args);
        ts::TrigEnv::call(self, m, func, &a, &[])
    }
    fn alloc(&mut self, _: &mut Mem, _: u32) -> u32 {
        panic!("alloc")
    }
    fn free(&mut self, m: &mut Mem, p: u32) {
        tricky_game::mempool::mem_free(m, p);
    }
    fn delete(&mut self, m: &mut Mem, p: u32) {
        tricky_game::mempool::mem_free(m, p);
    }
}

#[test]
fn the_start_script_matches_the_original() {
    let Some(mut r) = Runner::from_env() else { return };
    let (Ok(elf), Ok(disc)) = (std::env::var("TRICKY_ELF"), std::env::var("TRICKY_DISC")) else { return };
    let elf = std::fs::read(elf).expect("TRICKY_ELF");
    let mut files = Files::new(Disc::open(&disc).expect("TRICKY_DISC"));
    let loc = files.load("data/lang/american.loc").ok().flatten().map(LocFile::new);
    let card = std::env::temp_dir().join(format!("tricky-trigscript-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&card);
    let mut h = StartHost::new(&elf, loc, Box::new(files), &card);
    h.env.trap = ts::RUN_SCRIPT;
    while !h.frame(0, 0) {}
    let fe = h.front_end();
    h.env.vcall(&mut h.m, fe, 0x10);
    let _ = std::fs::remove_dir_all(&card);
    let (mut m, args) = h.env.trapped.take().expect("the start script run");
    let name = args[0];
    assert_eq!(tricky_game::libc::stricmp(&m, name, name), 0);

    let mut ram = vec![0u8; SP as usize];
    ram.copy_from_slice(&m.regions[0].1[..SP as usize]);
    r.mem.write(0, &ram).unwrap();
    r.step_limit = 50_000_000;
    for a in [
        ts::RUN_SCRIPT, ts::FIND_SCRIPT, ts::SCRIPT_ENTRY, ts::EFFECT_HEADER, ts::DELETE_SCRIPT_OBJECT,
        ts::SCRIPT_NODE_BY_NAME, ts::SCRIPT_NODE_EFFECT, ts::SCRIPT_NODE_BY_INDEX, ts::SCRIPT_NODE_DTOR, ts::RUN,
        ts::EXEC_OP, ts::SPAWN_CONTROLLER, ts::SPAWN_EFFECT, ts::TEX_FLIP_NODE_CTOR, ts::TEX_FLIP_CTOR, ts::TEX_FLIP_INIT,
        ts::TEX_FLIP_SET_FRAME, ts::EMITTER_NODE_CTOR, ts::PARTICLE_NODE_INIT_MEM, ts::PARTICLE_SYS_CREATE,
        ts::RAND_FX_FN, ts::RAND_GAME_RANGE, ts::BX_OBJ_NODE_DTOR,
        // stricmp, the pool, memset and memcpy, the lists, the nodes, the context, the objects, the random words
        0x2fcc98, 0x23d3b0, 0x23d420, 0x2cc808, 0x2ce114, 0x17d860, 0x17d8b0, 0x17cf50, 0x17d048, 0x17d0e0, 0x17dd00,
        0x17ddc0, 0x114f80, 0x14a040, 0x13ba30, 0x254a28, 0x13a840, 0x2401e0, 0x17d6e0, 0x1d5b60, 0x1d59e0, 0x1d58e0, 0x102f50, 0x1d5548, 0x1d5180, 0x1d5300, 0x1d52e8, 0x1d50b0, 0x17d4e8,
    ] {
        r.allow(a);
    }
    r.cpu.set_gpr(4, name as u64);
    r.call(ts::RUN_SCRIPT).unwrap_or_else(|e| panic!("the game's: {e}"));
    let mut theirs = vec![0u8; SP as usize];
    r.mem.read(0, &mut theirs).unwrap();

    ts::run_script(&mut m, &mut Ours, name);
    let ours = &m.regions[0].1;
    let diffs: Vec<usize> = (0..(SP - 0x1_0000) as usize).step_by(4).filter(|&o| theirs[o..o + 4] != ours[o..o + 4]).collect();
    let w = |v: &[u8], o: usize| u32::from_le_bytes(v[o..o + 4].try_into().unwrap());
    for &o in diffs.iter().take(20) {
        eprintln!("{o:#x}: ours {:#x}, the game's {:#x}", w(ours, o), w(&theirs, o));
    }
    assert!(diffs.is_empty(), "{} words differ", diffs.len());
    // the 57 objects' effects made: 45 texture flips on list 3, 12 emitters on list 4
    let count = |l: u32, ty: u32| {
        let mut n = tricky_game::bxlist::first(&m, ts::SET, l);
        let mut k = 0;
        while n != 0 {
            k += (m.r32(n + 0x14) == ty) as u32;
            n = tricky_game::bxlist::next_or_null(&m, ts::SET, n, l);
        }
        k
    };
    assert_eq!((count(3, 0xb), count(4, ts::EMITTER_TYPE), count(3, ts::SCRIPT_TYPE)), (45, 12, 0), "the flips, the emitters, the threads");
}
