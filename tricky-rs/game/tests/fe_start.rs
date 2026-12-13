//! The front end's start (`cFE3D` vf1 0x263b30, board row E1k2g1) in the start host (`tricky_game::starthost`), on the
//! game's bytes and the player's disc (TRICKY_ELF and TRICKY_DISC; skipped without them), over an empty virtual card:
//! the start screen run until it leaves, stage 1 (the archives, the front end made), then vf1. Steps 3 and 4 (the app's
//! +8) answered by the game's own code: the block pool, the world lists, the players, the animations' archive, the
//! renderer's texture manager, the effects' textures, the lens effects, the videos and the fonts; then the front end's
//! archive. Step 5 (row E1k2g2): the static constructors (`__main`), then the front end's course
//! (`Course_LoadRenderData` 0x25edf0): its resolve (0x252350, row E1k2g2d), sphere trees (0x25f598, E1k2g2e), models'
//! DMA (0x255df0) and texture and lightmap remaps (0x2606f8, 0x260898, E1k2g2f), then the start script
//! (`World_RunScript` 0x13bad8, E1k2g2g). Steps 6 and 7 (row E1k2g3): the fog, the sprites, the riders' archives
//! and loader, the new career and its first player, the 12 characters and the camera. Steps 8 to 10 (row E1k2g4):
//! the screens', platforms' and medals' models, the 10 movie screens, the scene's sound and the title screen, shown.
//! Every call vf1 makes is answered.

use tricky_data::big::Files;
use tricky_data::disc::Disc;
use tricky_data::loc::LocFile;
use tricky_game::starthost::{StartHost, APP};

#[test]
fn the_front_ends_start_runs_steps_three_and_four() {
    let (Ok(elf), Ok(disc)) = (std::env::var("TRICKY_ELF"), std::env::var("TRICKY_DISC")) else { return };
    let elf = std::fs::read(elf).expect("TRICKY_ELF");
    let mut files = Files::new(Disc::open(&disc).expect("TRICKY_DISC"));
    let loc = files.load("data/lang/american.loc").ok().flatten().map(LocFile::new);
    let card = std::env::temp_dir().join(format!("tricky-fe-start-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&card);
    let mut h = StartHost::new(&elf, loc, Box::new(files), &card);
    while !h.frame(0, 0) {}
    assert!(h.env.unknown.is_empty(), "calls not answered before the front end: {:x?}", h.env.unknown);
    let fe = h.front_end();
    h.env.vcall(&mut h.m, fe, 0x10);
    let m = &h.m;
    // step 3
    assert_eq!(m.r32(APP + 0x734), fe, "the app's front end");
    assert_ne!(m.r32(0x345e48), 0, "the block pool's allocation (`BlockMan_Init`)");
    for k in 0..2 {
        let p = m.r32(fe + 0x74 + 4 * k);
        assert_ne!(p, 0, "player {k}");
        assert_eq!(m.r32(p + 0x40), k, "player {k}'s number");
    }
    let r = m.r32(APP + 0x724);
    assert_ne!(m.r32(r + 0x47c), 0, "the renderer's texture manager");
    assert_ne!(m.r32(APP + 0x30), 0, "the effects loader");
    let v = m.r32(fe + 0x124);
    assert_ne!(v, 0, "the video manager");
    assert_eq!(m.r32(v + 0xc), 2, "its two streams");
    let menu = m.r32(APP + 0x60);
    assert_eq!((m.r32(menu + 0x1c), m.r32(menu + 0x18)), (0x3fb3_3333, 0x3fe6_6666), "the menu font's scales");
    // step 4: the front end's archive opened, closed and deleted
    assert_eq!(m.r32(fe + 0x1c), 0, "the front end's archive deleted");
    let unknown = &h.env.unknown;
    eprintln!("unanswered: {unknown:x?}");
    // step 5 (row E1k2g2): the static constructors `__main` runs, every one hosted (row E1k2g2c2: the six that build
    // objects too), then the front end's course (`Course_LoadRenderData` 0x25edf0 on `gWorld`): the specular textures
    // from `specmap.ssh`, the patch cache with one record, the grid and the course's data loaded
    let ctors = tricky_game::crt::ctors(m);
    assert!(unknown.iter().all(|f| !ctors.contains(f)), "static constructors not hosted: {unknown:x?}");
    assert_eq!(m.r32(0x3211a8 + 0x710 + 0x10), tricky_game::asyncbig::VT, "the animation bank's archive");
    assert_ne!(m.r32(tricky_game::asyncbig::FILES), 0, "the archives' count");
    assert_eq!(m.r8(0x347e10 + 0x44), 0xff, "the widgets' event record not picked");
    assert_eq!(m.r32(0x32edc0), 0x10, "the race scene");
    assert_eq!(m.r32(0x32ecf0 + 0xc8), 0xc, "the pre-race selection cleared");
    assert_eq!((m.r32(0x335258), m.r32(0x3cd620 + 4 * 77)), (0, 77), "the career's tables");
    for cam in [0x335730, 0x3368b0] {
        assert_eq!(m.r32(cam + 0xeb8), 0x3830a8, "the camera {cam:#x} built");
    }
    assert_eq!(m.r32(0x346488 + 0x10), 0x388350, "the world made (`cCourseResolve`)");
    assert_ne!(m.r32(0x33efb8), 0, "the light manager");
    let r = m.r32(APP + 0x724);
    assert!(m.r32(r + 0x644) != 0 && m.r32(r + 0x648) != 0, "the specular textures");
    assert_eq!(m.r32(0x346488 + 0x28), 1, "the patch cache's one record");
    for f in ["data/textures/specmap.ssh", "|data/models/ssxfe.ltg", "|data/models/ssxfe.pbd"] {
        assert!(h.env.loaded.iter().any(|l| l == f), "{f} loaded");
    }
    // the world resolved (row E1k2g2d, `cCourseResolve_Common::Resolve` 0x252350): the grid and the data kept, the
    // index tables on the stack, the grid's TGroup table and the data's material table made pointers into the files
    let w = 0x346488;
    let (ltg, pbd) = (m.r32(w), m.r32(w + 4));
    assert!(ltg != 0 && pbd != 0, "the world's grid and data");
    assert_eq!(m.r32(w + 0xc), m.r32(w + 8) + 0x3e80, "the index tables");
    assert!(m.r32(ltg + 0x4c) > ltg && m.r32(pbd + 0x54) > pbd, "the files resolved");
    // the `.ssf` loaded (row E1k2g2e, `Course_LoadSphereTrees` 0x25f598): kept at +0x14 with its offsets made
    // addresses, every object given its physics record (+0xec; its flags at +0xe8 are the front end's after it)
    assert!(h.env.loaded.iter().any(|l| l == "|data/models/ssxfe.ssf"), "the .ssf loaded");
    let ssf = m.r32(w + 0x14);
    assert!(ssf != 0 && m.r16(ssf + 4) == 0x1500 && m.r32(ssf + 0x38) > ssf, "the .ssf kept and resolved");
    let inst = tricky_game::course_lookup::instance(&m, w, 0);
    let rec = m.r32(inst + 0xec);
    let recs = m.r32(ssf + 0x38);
    assert!(rec >= recs && (rec - recs) % 0x18 == 0, "the first object's physics record");
    // the textures (row E1k2g2f, `Course_RemapTextures` 0x2606f8, `Course_RemapLightmapTextures` 0x260898): the
    // `.ssh` and the lightmaps' handed to the renderer, the first material's texture number made the renderer's
    for f in ["|data/models/ssxfe.ssh", "|data/models/ssxfe_L.ssh"] {
        assert!(h.env.loaded.iter().any(|l| l == f), "{f} loaded");
    }
    let mat = tricky_game::course_lookup::material(&m, w, 0);
    assert!(m.r16(mat) < 0x100, "the first material's texture");
    // the start script (row E1k2g2g, `World_RunScript` 0x13bad8): its threads done and deleted, the objects' 45
    // texture flips on list 3 and 12 particle emitters on list 4 (`tests/trigscript_game.rs` checks every byte)
    let count = |l: u32, ty: u32| {
        let mut n = tricky_game::bxlist::first(m, 0x337c60, l);
        let mut k = 0;
        while n != 0 {
            k += (m.r32(n + 0x14) == ty) as u32;
            n = tricky_game::bxlist::next_or_null(m, 0x337c60, n, l);
        }
        k
    };
    assert_eq!((count(3, 0xb), count(4, 0x3eb), count(3, 0x3e9)), (45, 12, 0), "the flips, the emitters, the threads");
    // steps 6 and 7 (row E1k2g3): the archives and the rider loader (fe+0xc..0x18), the 12 characters (fe+0x20..)
    // and the camera (fe+0x50); the career's relation table (`gRelTable` 0x3352b4) with Elise's friend Moby (7)
    for at in [0xc, 0x10, 0x14, 0x18, 0x50] {
        assert_ne!(m.r32(fe + at), 0, "fe+{at:#x}");
    }
    for k in 0..12 {
        assert_ne!(m.r32(fe + 0x20 + 4 * k), 0, "character {k}");
    }
    let rel = m.r32(0x3352b4);
    assert_ne!(rel, 0, "the relation table");
    assert_eq!(m.r32(rel + 0x70 + 0xc), 1, "a friend");
    // the drawn list (fe+0x80, row E1k2g3a, `List_PushBack` 0x2ac140): the camera, then the characters' group
    let (l, t) = (fe + 0x80, fe + 0x80 + 0x10);
    let (mut n, mut drawn) = (m.r32(l + 8), vec![]);
    while n != t && drawn.len() < 64 {
        drawn.push(n);
        n = m.r32(n + 8);
    }
    let cam = drawn.iter().position(|&n| n == m.r32(fe + 0x50)).expect("the camera drawn");
    assert!(drawn.len() > cam + 1, "the characters' group after the camera");
    // steps 8 to 10 (row E1k2g4): the 10 movie screens (fe+0xfc..) drawn, the scene's sound (fe+0xa4), the title
    // screen made and first (0x3471fc), and the app's step 10
    for k in 0..10 {
        let o = m.r32(fe + 0xfc + 4 * k);
        assert!(o != 0 && drawn.contains(&o), "movie screen {k}");
    }
    assert_eq!(m.r32(m.r32(fe + 0xa4)), tricky_game::fe_sound::SOUND_VTABLE, "the scene's sound");
    let title = m.r32(0x3471fc);
    assert_eq!(m.r32(title + 0xc), tricky_game::fe_title::VTABLE, "the title screen");
    assert_eq!(m.r32(APP + 8), 10, "vf1's last step");
    assert!(unknown.is_empty(), "calls not answered: {unknown:x?}");
    let _ = std::fs::remove_dir_all(&card);
}

/// vf1 in the career's mode 16 (row E1k2g4a): its step 9 starts the fade in (`FE3DTransition_Start` 0x1ff648 on the
/// renderer's fades, gApp+0x72c: 0 in, 1 s held, half a second out, black), every call answered
#[test]
fn the_front_ends_start_fades_in_in_mode_16() {
    let (Ok(elf), Ok(disc)) = (std::env::var("TRICKY_ELF"), std::env::var("TRICKY_DISC")) else { return };
    let elf = std::fs::read(elf).expect("TRICKY_ELF");
    let files = Files::new(Disc::open(&disc).expect("TRICKY_DISC"));
    let card = std::env::temp_dir().join(format!("tricky-fe-start16-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&card);
    let mut h = StartHost::new(&elf, None, Box::new(files), &card);
    while !h.frame(0, 0) {}
    let career = tricky_game::app::CAREER;
    h.m.w32(career + 0x3260, 16);
    let fe = h.front_end();
    h.env.vcall(&mut h.m, fe, 0x10);
    let _ = std::fs::remove_dir_all(&card);
    let m = &h.m;
    assert_eq!(m.r32(career + 0x3260), 16, "the mode kept");
    let t = m.r32(m.r32(tricky_game::fe3dstate::GAPP) + 0x72c);
    assert_eq!((m.r32(t), m.r32(t + 4)), (1, 2), "the fade running, coming in");
    let times: Vec<f32> = (0..3).map(|k| f32::from_bits(m.r32(t + 0xc + 4 * k))).collect();
    assert_eq!(times, [0.0, 1.0, 0.5], "its times");
    assert_eq!(m.r32(APP + 8), 10, "vf1's last step");
    assert!(h.env.unknown.is_empty(), "calls not answered: {:x?}", h.env.unknown);
}

/// The front end's start (`cFE3D` vf4 0x2637a0, `fe_manager::fe_start`) after vf1, on a career's first start: the
/// twelve riders loaded through the async rider loader and their skins built (`BdrLoad_BuildSkin` 0x201138: the
/// skin's +0x3f14), the scene closed (+0xc), the logo film (eabig.mpc) on top of the screens, its next the intro
/// (ssxintro.mpc), whose next is the first screen (0x3471fc); the career's +0x3260 2, +8 1; every call answered
#[test]
fn the_front_ends_start_loads_the_riders_and_pushes_the_boot_films() {
    let (Ok(elf), Ok(disc)) = (std::env::var("TRICKY_ELF"), std::env::var("TRICKY_DISC")) else { return };
    let elf = std::fs::read(elf).expect("TRICKY_ELF");
    let files = Files::new(Disc::open(&disc).expect("TRICKY_DISC"));
    let card = std::env::temp_dir().join(format!("tricky-fe-start4-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&card);
    let mut h = StartHost::new(&elf, None, Box::new(files), &card);
    while !h.frame(0, 0) {}
    let career = tricky_game::app::CAREER;
    assert_eq!(h.m.r32(career + 0x3260), 1, "a first start");
    let fe = h.front_end();
    h.env.vcall(&mut h.m, fe, 0x10);
    h.env.vcall(&mut h.m, fe, 0x28);
    let _ = std::fs::remove_dir_all(&card);
    let m = &h.m;
    assert!(h.env.unknown.is_empty(), "calls not answered: {:x?}", h.env.unknown);
    for k in 0..12 {
        let rider = m.r32(m.r32(fe + 0x20 + 4 * k) + 0xac);
        assert_eq!(m.r32(rider + 0x79c + 0x3f14), 1, "rider {k}'s skin built");
    }
    assert_eq!(m.r32(fe + 0xc), 0, "the scene closed");
    let name = |s: u32| (0..).map(|k| m.r8(s + 0x54 + k)).take_while(|&c| c != 0).map(char::from).collect::<String>();
    let logo = tricky_game::fe_helpers::last(m, fe + 0xa8);
    assert_eq!(logo, m.r32(fe + 0xf8), "the logo on top");
    assert!(name(logo).to_lowercase().contains("eabig"), "the logo's film: {}", name(logo));
    let intro = m.r32(logo + 0x15c);
    assert!(name(intro).to_lowercase().contains("ssxintro"), "the intro's film: {}", name(intro));
    assert_eq!(m.r32(intro + 0x15c), m.r32(0x3471fc), "then the first screen");
    assert_eq!(m.r32(career + 0x3260), 2, "the films played once");
    assert_eq!(m.r32(fe + 8), 1);
}

/// The front end's frame (`cFE3D` vf5 0x265398, `fe_manager::update`) after vf1 and vf4, frame by frame on the game's
/// memory with no input: the logo film (eabig.mpc) then the intro (ssxintro.mpc) played (`cPS2VideoPlayer` vf1
/// 0x2ba560, the host's stand-in keeping the film for the app), then the title screen (`cFE3DStateTitle`, table
/// 0x3b3350) on top; after 0xe11 idle frames the attract film pushed (0x3a8d48) and played, and the title back; every
/// call answered
#[test]
fn the_front_ends_frame_plays_the_boot_films_then_the_title() {
    let (Ok(elf), Ok(disc)) = (std::env::var("TRICKY_ELF"), std::env::var("TRICKY_DISC")) else { return };
    let elf = std::fs::read(elf).expect("TRICKY_ELF");
    let files = Files::new(Disc::open(&disc).expect("TRICKY_DISC"));
    let card = std::env::temp_dir().join(format!("tricky-fe-frame-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&card);
    let mut h = StartHost::new(&elf, None, Box::new(files), &card);
    while !h.frame(0, 0) {}
    let fe = h.front_end();
    h.env.vcall(&mut h.m, fe, 0x10);
    h.env.vcall(&mut h.m, fe, 0x28);
    let top = |h: &StartHost| {
        let s = tricky_game::fe_helpers::last(&h.m, fe + 0xa8);
        h.m.r32(s + 0xc)
    };
    const TITLE: u32 = 0x3b3350;
    let mut title_at = None;
    for k in 0..10 {
        h.env.vcall(&mut h.m, fe, 0x30);
        if title_at.is_none() && top(&h) == TITLE {
            title_at = Some(k);
        }
    }
    assert!(h.env.unknown.is_empty(), "calls not answered: {:x?}", h.env.unknown);
    assert_eq!(h.env.films, ["data/video/eabig.mpc", "data/video/ssxintro.mpc"]);
    assert!(title_at.is_some(), "the title on top after the films");
    assert_eq!(h.m.r32(fe + 0xf8), 0, "no film screen left");
    for _ in 10..0xe11 + 20 {
        h.env.vcall(&mut h.m, fe, 0x30);
    }
    let _ = std::fs::remove_dir_all(&card);
    assert!(h.env.unknown.is_empty(), "calls not answered: {:x?}", h.env.unknown);
    assert_eq!(h.env.films.len(), 3, "the attract film played: {:?}", h.env.films);
    let attract = (0..).map(|k| h.m.r8(0x3a8d48 + k)).take_while(|&c| c != 0).map(char::from).collect::<String>();
    assert!(h.env.films[2].ends_with(&attract), "{} for {attract}", h.env.films[2]);
    assert_eq!(top(&h), TITLE, "the title back on top");
}
