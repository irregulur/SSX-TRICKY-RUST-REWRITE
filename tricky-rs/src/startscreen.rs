//! The start screen in the app (row E1k2b): `cStartScreenSingle`, the app's first module (`App_MainLoop` 0x17c6e8),
//! run by [`tricky_game::starthost`] on the disc's `SLUS_203.26` over the virtual memory card (a folder next to the
//! program, `memcard/`). It checks the card, says what it finds and, when a settings save is there, the career takes
//! it (`cStartScreenSingle` state 6, 0x1845e0: the block copied over the career's saved part and its audio
//! settings applied). The boot films ([`crate::bootfilms`], the front end's) wait until it has left.
//!
//! What it draws (its quads and strings in the 640 × 480 screen) is shown as UI nodes over a black screen.

use bevy::prelude::*;
use tricky_game::controls::PadDevice;
use tricky_game::starthost::{Draw, StartHost};

use crate::sfnfont::SfnText;
use crate::{bootfilms, padhost, ui, GameTick};

#[derive(Resource, Default)]
pub struct StartScreen {
    host: Option<StartHost>,
    dev: PadDevice,
    /// the textures by their index in the host's list, and their sizes
    sheets: Vec<(Handle<Image>, Vec2)>,
    root: Option<Entity>,
    shown: Vec<Draw>,
}

#[derive(Component)]
struct StartNode;

pub fn plugin(app: &mut App) {
    app.init_resource::<StartScreen>().add_systems(Startup, start).add_systems(Update, run.before(ui::menus));
}

/// The virtual card's folder. STANDIN: our place for the PS2's memory card in slot 1
pub fn card_root() -> std::path::PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_default().join("memcard")
}

/// The disc's (`TRICKY_DISC`) executable, its American strings and its files by the game's path, with the game's
/// archives mounted or (`mounted` false: the app before its stage 1, which mounts them) not
pub fn disc(mounted: bool) -> Option<(Vec<u8>, Option<tricky_data::loc::LocFile>, tricky_game::starthost::Files)> {
    let p = std::env::var("TRICKY_DISC").ok()?;
    let mut disc = tricky_data::disc::Disc::open(&p).ok()?;
    let elf = disc.read_path("/SLUS_203.26").ok().flatten()?;
    let loc = disc.read_path("/DATA/LANG/AMERICAN.LOC").ok().flatten().map(tricky_data::loc::LocFile::new);
    let mut files = tricky_data::big::Files::new(disc);
    if mounted {
        let _ = files.mount_game_archives();
    }
    Some((elf, loc, Box::new(files)))
}

/// The settings save's file on the card (`"%s-%s%04d"` 0x391ef8 with the game code, `"SET"` and 1: the folder and
/// the file are both `BASLUS-20326-SET0001`)
pub fn card_save_file() -> std::path::PathBuf {
    card_root().join("BASLUS-20326-SET0001").join("BASLUS-20326-SET0001")
}

/// The career (`Career`'s bytes, from its start) written to the card the game's way: `Career_SaveToCard`
/// 0x1d2078 and the memory card overlay ([`tricky_game::cardsave`]) on the disc's executable, the player's answers
/// all yes (STANDIN until the front end's card screen shows them, G9y4). Whether it was written.
pub fn card_save(career: &[u8]) -> bool {
    let Some((elf, loc, read)) = disc(true) else {
        eprintln!("career: no disc (TRICKY_DISC), not saved");
        return false;
    };
    let mut s = tricky_game::cardsave::CardSave::new(&elf, loc, read, card_root(), career);
    let (seen, ok) = s.run_confirmed();
    if !ok {
        eprintln!("career: the save to the card failed ({seen:x?}: {})", s.message());
    }
    ok
}

/// The screen made at the app's start, with the disc (`TRICKY_DISC`) and when the app opens on the menus; the boot
/// films held until it leaves. STANDIN: `TRICKY_NOBOOT=1` leaves it out (ours, for quick runs), as the films.
fn start(mut st: ResMut<StartScreen>, mut boot: ResMut<bootfilms::Boot>, game: Res<ui::Game>) {
    let ours = std::env::var("TRICKY_NOBOOT").is_ok_and(|v| v != "0") || std::env::var("TRICKY_MOVIE").is_ok();
    if game.screen != ui::Screen::Menu || ours {
        return;
    }
    let Some((elf, loc, read)) = disc(false) else { return };
    st.host = Some(StartHost::new(&elf, loc, read, card_root()));
    boot.held = true;
}

/// The SSH files the screen loaded, searched for its textures' shapes (each made a texture of the app's once)
fn sheets(host: &StartHost, have: usize, images: &mut Assets<Image>) -> Vec<(Handle<Image>, Vec2)> {
    let mut out = Vec::new();
    let mut files: Vec<Vec<u8>> = Vec::new();
    for name in host.textures().iter().skip(have) {
        if files.is_empty() {
            let Some(disc) = std::env::var("TRICKY_DISC").ok().and_then(|p| tricky_data::disc::Disc::open(p).ok()) else { break };
            let mut f = tricky_data::big::Files::new(disc);
            let _ = f.mount_game_archives();
            files = host.env.loaded.iter().filter(|p| p.to_ascii_lowercase().ends_with(".ssh")).filter_map(|p| f.load(p).ok().flatten()).collect();
        }
        let img = files.iter().filter_map(|b| tricky_data::ssh::SshFile::open(b).ok()).find_map(|s| s.find(name).and_then(|sh| sh.image.clone()));
        let Some(img) = img else {
            out.push((Handle::default(), Vec2::ONE));
            continue;
        };
        let size = Vec2::new(img.width as f32, img.height as f32);
        out.push((
            images.add(Image::new(
                bevy::render::render_resource::Extent3d { width: img.width as u32, height: img.height as u32, depth_or_array_layers: 1 },
                bevy::render::render_resource::TextureDimension::D2,
                img.rgba_modulated(),
                bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
                bevy::asset::RenderAssetUsages::default(),
            )),
            size,
        ));
    }
    out
}

/// Each game tick a frame of the screen with the first pad's buttons; when it leaves, the career it read (if any)
/// taken and the films let go. Its draws shown.
#[allow(clippy::too_many_arguments)]
fn run(
    tick: Res<GameTick>, keys: Res<ButtonInput<KeyCode>>, pads: Query<&Gamepad>, mut st: ResMut<StartScreen>,
    mut boot: ResMut<bootfilms::Boot>, mut career: ResMut<ui::CareerRes>, mut levels: ResMut<ui::AudioLevels>,
    mut images: ResMut<Assets<Image>>, mut commands: Commands,
) {
    let st = &mut *st;
    let Some(host) = st.host.as_mut() else { return };
    let mut left = false;
    for _ in 0..tick.n {
        let rec = padhost::bevy_to_record(&keys, pads.iter().next(), false);
        st.dev.read(rec.buttons, Some(rec.sticks.map(|s| s as u8)));
        if host.frame(st.dev.prev, st.dev.buttons) {
            left = true;
            break;
        }
    }
    if left {
        // state 6: the block over the career's saved part, then `Audio_ApplySettings` with it
        if let Some(block) = host.loaded_career() {
            println!("start screen: the career from the memory card");
            let c = &mut career.0;
            c.bytes[tricky_game::career::SAVE_START..tricky_game::career::SAVE_START + block.len()].copy_from_slice(&block);
            c.apply_audio(&mut Some(&mut *levels as &mut dyn tricky_game::career::AudioSettings));
        }
        // stage 1 (`App_OpenBigFiles` 0x17bdf8, `cFE3D::cFE3D` 0x263280 with 1) ran in the host as the screen left:
        // on the career's first start the front end's start plays the boot films
        boot.release(host.first_start());
        st.host = None;
        if let Some(r) = st.root.take() {
            commands.entity(r).despawn();
        }
        return;
    }
    let have = st.sheets.len();
    if host.textures().len() > have {
        let more = sheets(host, have, &mut images);
        st.sheets.extend(more);
    }
    if st.root.is_some() && host.draws() == st.shown.as_slice() {
        return;
    }
    st.shown = host.draws().to_vec();
    if let Some(r) = st.root.take() {
        commands.entity(r).despawn();
    }
    // the screen cleared black under what it draws (the renderer's clear, inferred)
    let full = || Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() };
    let px = |v: f32| Val::Vw(v / 640.0 * 100.0);
    let py = |v: f32| Val::Vh(v / 480.0 * 100.0);
    let root = commands.spawn((full(), BackgroundColor(Color::BLACK), GlobalZIndex(9000), StartNode)).id();
    let sheets = &st.sheets;
    commands.entity(root).with_children(|p| {
        for d in &st.shown {
            match d {
                Draw::Quad { sheet, uv, x, y, w, h, rgba } => {
                    let (image, size) = sheets.get(*sheet as usize).cloned().unwrap_or((Handle::default(), Vec2::ONE));
                    let (u0, u1, v0, v1) = (uv[1] * size.x, uv[2] * size.x, uv[0] * size.y, uv[3] * size.y);
                    let img = ImageNode {
                        image,
                        rect: ((*sheet as usize) < sheets.len()).then(|| Rect::new(u0.min(u1), v0.min(v1), u0.max(u1), v0.max(v1))),
                        flip_x: u0 > u1,
                        flip_y: v0 > v1,
                        color: Color::srgba(rgba[0], rgba[1], rgba[2], rgba[3]),
                        ..default()
                    };
                    let node = Node { position_type: PositionType::Absolute, left: px(*x), top: py(*y), width: px(*w), height: py(*h), ..default() };
                    p.spawn((img, node));
                }
                Draw::Text { text, x, y, scale, rgba } => {
                    let color = Color::srgba(rgba[0], rgba[1], rgba[2], rgba[3]);
                    p.spawn((full(), SfnText { font: 1, text: text.clone(), x: *x, y: *y, scale: *scale, color, ..default() }));
                }
            }
        }
    });
    st.root = Some(root);
}
