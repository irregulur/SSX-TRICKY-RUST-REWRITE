//! The start screen in the app (row E1k2b): `cStartScreenSingle`, the app's first module (`App_MainLoop` 0x17c6e8),
//! run by [`tricky_game::starthost`] on the disc's `SLUS_203.26` over the virtual memory card (a folder next to the
//! program, `memcard/`). It checks the card, says what it finds and, when a settings save is there, the career takes
//! it (`cStartScreenSingle` state 6, 0x1845e0: the block copied over the career's saved part and its audio
//! settings applied). The boot films ([`crate::bootfilms`], the front end's) wait until it has left.
//!
//! What it draws (its quads and strings in the 640 × 480 screen) is shown as UI nodes over a black screen.

use std::sync::atomic::{AtomicBool, Ordering};

use bevy::prelude::*;
use tricky_game::cardsave::{CardSave, CardScreen, CardViewKind, SPRITE_ACCEPT};
use tricky_game::controls::PadDevice;
use tricky_game::input::KeyRepeat;
use tricky_game::loadscreen::{FirstLoadFrame, FirstLoadHost};
use tricky_game::starthost::{Draw, StartHost};

use crate::sfnfont::SfnText;
use crate::{bootfilms, padhost, ui, GameTick};

static SAVE_PENDING: AtomicBool = AtomicBool::new(false);

/// Queue a frame-driven memory card save (`CardSaveOverlay`, row E1k2e) for the next menu/results frame.
pub fn request_card_save() {
    SAVE_PENDING.store(true, Ordering::Relaxed);
}

#[derive(Resource, Default)]
pub struct StartScreen {
    host: Option<StartHost>,
    dev: PadDevice,
    /// the textures by their index in the host's list, and their sizes
    sheets: Vec<(Handle<Image>, Vec2)>,
    root: Option<Entity>,
    shown: Vec<Draw>,
}

/// Frame-driven memory card save overlay (row E1k2e): runs [`CardSave`] (`cMCOverlayManager` 0x1ce490 +
/// `cFEStateMCOverlay` table 0x3b1398) one tick at a time and shows the game's own slot, overwrite and completion
/// screens to the player.
#[derive(Resource, Default)]
pub struct CardSaveOverlay {
    active: Option<CardSave>,
    dev: PadDevice,
    keys: KeyRepeat,
    root: Option<Entity>,
    shown: Option<CardScreen>,
}

impl CardSaveOverlay {
    /// Whether the memory card save overlay is currently active (menus take no input under it).
    pub fn showing(&self) -> bool {
        self.active.is_some()
    }
}

/// First loading screen (`cFirstLoad` 0x2455c0..0x245838, `tricky_game::loadscreen`, row E1k3): shown in the
/// game's order after the start screen leaves and before the boot films, fading in over `data/textures/splash.ssh`
/// (`spla`) with `"LOADING..."` (`LOC(0x175)` at `(28, 430)`) and fading out to black.
#[derive(Resource, Default)]
pub struct FirstLoadOverlay {
    host: Option<FirstLoadHost>,
    first_start: bool,
    splash: Option<Handle<Image>>,
    root: Option<Entity>,
    shown: Option<FirstLoadFrame>,
}

impl FirstLoadOverlay {
    /// Start `cFirstLoad` after the start screen leaves; returns false if the splash could not be loaded (caller
    /// releases `Boot` directly).
    fn begin(&mut self, first_start: bool, images: &mut Assets<Image>) -> bool {
        let Some(p) = std::env::var("TRICKY_DISC").ok() else { return false };
        let Ok(mut d) = tricky_data::disc::Disc::open(&p) else { return false };
        let loc = d.read_path("/DATA/LANG/AMERICAN.LOC").ok().flatten().map(tricky_data::loc::LocFile::new);
        let loading_text = loc.as_ref().and_then(|l| l.get(0x175)).unwrap_or_default();
        let splash_bytes = d.read_path("/DATA/TEXTURES/SPLASH.SSH").ok().flatten();
        let splash = splash_bytes
            .as_deref()
            .and_then(|b| tricky_data::ssh::SshFile::open(b).ok())
            .and_then(|s| s.find("spla").or_else(|| s.shapes.first()).and_then(|sh| sh.image.clone()))
            .map(|img| {
                images.add(Image::new(
                    bevy::render::render_resource::Extent3d {
                        width: img.width as u32,
                        height: img.height as u32,
                        depth_or_array_layers: 1,
                    },
                    bevy::render::render_resource::TextureDimension::D2,
                    img.rgba_modulated(),
                    bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
                    bevy::asset::RenderAssetUsages::default(),
                ))
            });
        self.first_start = first_start;
        self.splash = splash;
        self.shown = None;
        self.host = Some(FirstLoadHost::new(loading_text));
        true
    }
}

#[derive(Component)]
struct StartNode;

#[derive(Component)]
struct FirstLoadNode;

#[derive(Component)]
struct CardSaveNode;

pub fn plugin(app: &mut App) {
    app.init_resource::<StartScreen>()
        .init_resource::<FirstLoadOverlay>()
        .init_resource::<CardSaveOverlay>()
        .add_systems(Startup, start)
        .add_systems(Update, (run, run_first_load, run_card_save).chain().before(ui::menus));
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

/// Step `cFirstLoad` (`FirstLoadHost`, row E1k3) one tick per `GameTick` after the start screen leaves; when its
/// fade-out finishes (`cFlakeSpinnerLoad::vf3` 0x244490), despawn the overlay and release the boot films.
fn run_first_load(
    tick: Res<GameTick>, mut fl: ResMut<FirstLoadOverlay>, mut boot: ResMut<bootfilms::Boot>, mut commands: Commands,
) {
    let fl = &mut *fl;
    let Some(host) = fl.host.as_mut() else { return };
    let mut frame = None;
    let mut done = false;
    for _ in 0..tick.n {
        let (f, d) = host.step(true);
        frame = Some(f);
        if d {
            done = true;
            break;
        }
    }
    if done {
        fl.host = None;
        fl.shown = None;
        if let Some(r) = fl.root.take() {
            commands.entity(r).despawn();
        }
        boot.release(fl.first_start);
        return;
    }
    let Some(frame) = frame else { return };
    if fl.root.is_some() && fl.shown.as_ref() == Some(&frame) {
        return;
    }
    fl.shown = Some(frame.clone());
    if let Some(r) = fl.root.take() {
        commands.entity(r).despawn();
    }
    let full = || Node {
        position_type: PositionType::Absolute,
        left: Val::Px(0.0),
        top: Val::Px(0.0),
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        ..default()
    };
    let root = commands.spawn((full(), BackgroundColor(Color::BLACK), GlobalZIndex(9050), FirstLoadNode)).id();
    let splash = fl.splash.clone();
    commands.entity(root).with_children(|p| {
        if frame.show_splash {
            if let Some(image) = splash {
                p.spawn((full(), ImageNode { image, ..default() }));
            }
        }
        if let Some((text, x, y, scale)) = &frame.loading_text {
            if !text.is_empty() {
                // `PRINTF_SHADOWED_A` 0x19d568: drop shadow then white text at (28, 430)
                p.spawn((full(), SfnText { font: 1, text: text.clone(), x: *x + 2.0, y: *y + 2.0, scale: *scale, color: Color::BLACK, ..default() }));
                p.spawn((full(), SfnText { font: 1, text: text.clone(), x: *x, y: *y, scale: *scale, color: Color::WHITE, ..default() }));
            }
        }
        if let Some([r, g, b, a]) = frame.fade_rgba {
            p.spawn((full(), BackgroundColor(Color::srgba(r, g, b, a))));
        }
    });
    fl.root = Some(root);
}

/// Start a queued memory card save when safe (not during start screen, first load, boot films, or active riding)
/// and step it over frames with player input (`cFEStateMCOverlay` vf2 0x290de0 + vf54 0x2917b0, row E1k2e).
#[allow(clippy::too_many_arguments)]
fn run_card_save(
    tick: Res<GameTick>, keys: Res<ButtonInput<KeyCode>>, pads: Query<&Gamepad>,
    st: Res<StartScreen>, fl: Res<FirstLoadOverlay>, boot: Res<bootfilms::Boot>, game: Res<ui::Game>, career: Res<ui::CareerRes>,
    mut overlay: ResMut<CardSaveOverlay>, mut commands: Commands,
) {
    let overlay = &mut *overlay;
    if overlay.active.is_none()
        && SAVE_PENDING.load(Ordering::Relaxed)
        && st.host.is_none()
        && fl.host.is_none()
        && !boot.showing()
        && game.screen != ui::Screen::Playing
    {
        SAVE_PENDING.store(false, Ordering::Relaxed);
        if std::env::var("TRICKY_SIM").is_ok() {
            return;
        }
        let Some((elf, loc, read)) = disc(true) else {
            eprintln!("career: no disc (TRICKY_DISC), not saved");
            return;
        };
        overlay.dev = PadDevice::default();
        overlay.keys = KeyRepeat::default();
        overlay.shown = None;
        overlay.active = Some(CardSave::new(&elf, loc, read, card_root(), &career.0.bytes));
    }

    let Some(save) = overlay.active.as_mut() else { return };
    for _ in 0..tick.n {
        let mut rec = padhost::bevy_to_record(&keys, pads.iter().next(), false);
        // Keyboard menu navigation mapped to PS2 pad buttons so `KeyRepeat` + `fe_mcard::pad_buttons` 0x290de0 work
        // on keyboard as well as gamepad (Space = Cross 0x64, Enter = Start 0x0d, Esc = Triangle 0x62).
        if keys.pressed(KeyCode::Escape) { rec.buttons |= padhost::LIBPAD_TRIANGLE; }
        if keys.pressed(KeyCode::ArrowUp) || keys.pressed(KeyCode::KeyW) { rec.buttons |= padhost::LIBPAD_UP; }
        if keys.pressed(KeyCode::ArrowDown) || keys.pressed(KeyCode::KeyS) { rec.buttons |= padhost::LIBPAD_DOWN; }
        overlay.dev.read(rec.buttons, Some(rec.sticks.map(|s| s as u8)));
        overlay.keys.update(overlay.dev.buttons);
        let key = overlay.keys.key;
        save.frame_key(key);
        if save.is_done() {
            break;
        }
    }

    if save.is_done() {
        if !save.succeeded() {
            eprintln!("career: the save to the card ended without writing ({:#x}: {})", save.state(), save.message());
        }
        overlay.active = None;
        overlay.shown = None;
        if let Some(r) = overlay.root.take() {
            commands.entity(r).despawn();
        }
        return;
    }

    let view = save.view().clone();
    if overlay.root.is_some() && overlay.shown.as_ref() == Some(&view) {
        return;
    }
    overlay.shown = Some(view.clone());
    if let Some(r) = overlay.root.take() {
        commands.entity(r).despawn();
    }
    if matches!(view.kind, CardViewKind::Hidden) {
        return;
    }

    // STANDIN: 2D Bevy UI layout for `cFEStateMCOverlay`'s 3D widgets (builder 0x28f3e0, until `cFE3D` draws widgets)
    let full = || Node {
        position_type: PositionType::Absolute,
        left: Val::Px(0.0),
        top: Val::Px(0.0),
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        ..default()
    };
    let root = commands
        .spawn((full(), BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.78)), GlobalZIndex(9100), CardSaveNode))
        .id();
    let white = Color::WHITE;
    let gold = Color::srgb(0.953, 0.729, 0.106);
    let dim = Color::srgb(0.8, 0.85, 0.9);
    commands.entity(root).with_children(|p| {
        let mut line = |text: String, x: f32, y: f32, scale: f32, color: Color| {
            if !text.is_empty() {
                p.spawn((full(), SfnText { font: 1, text, x, y, scale, color, ..default() }));
            }
        };
        line(view.title.clone(), 40.0, 60.0, 1.35, gold);
        match &view.kind {
            CardViewKind::Hidden => {}
            CardViewKind::Message { header, detail, text, prompt } => {
                line(header.clone(), 40.0, 120.0, 1.0, dim);
                line(detail.clone(), 40.0, 150.0, 0.9, dim);
                line(text.clone(), 40.0, 220.0, 1.05, white);
                if let Some(pr) = prompt {
                    line(pr.clone(), 40.0, 310.0, 0.95, gold);
                }
            }
            CardViewKind::Slots { header, detail, slots, selected, accept, back } => {
                line(header.clone(), 40.0, 115.0, 1.0, dim);
                line(detail.clone(), 40.0, 145.0, 0.9, dim);
                for (i, slot) in slots.iter().enumerate() {
                    let prefix = if i == *selected { "> " } else { "  " };
                    let color = if i == *selected { gold } else { white };
                    line(format!("{prefix}{}: {slot}", i + 1), 60.0, 195.0 + i as f32 * 34.0, 1.1, color);
                }
                line(format!("[X / Space] {accept}    [Tri / Esc] {back}"), 40.0, 380.0, 0.95, dim);
            }
            CardViewKind::Dialog { text, buttons } => {
                line(text.clone(), 40.0, 180.0, 1.05, white);
                let mut hint = String::new();
                for (k, b) in buttons.iter().enumerate() {
                    if k > 0 {
                        hint.push_str("    ");
                    }
                    let tag = if b.sprite == SPRITE_ACCEPT { "[X / Space]" } else { "[Tri / Esc]" };
                    hint.push_str(&format!("{tag} {}", b.label));
                }
                line(hint, 40.0, 340.0, 1.0, gold);
            }
        }
    });
    overlay.root = Some(root);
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
/// taken, `cFirstLoad` (`FirstLoadOverlay`, row E1k3) shown before the boot films, and its draws shown.
#[allow(clippy::too_many_arguments)]
fn run(
    tick: Res<GameTick>, keys: Res<ButtonInput<KeyCode>>, pads: Query<&Gamepad>, mut st: ResMut<StartScreen>,
    mut fl: ResMut<FirstLoadOverlay>, mut boot: ResMut<bootfilms::Boot>, mut career: ResMut<ui::CareerRes>,
    mut levels: ResMut<ui::AudioLevels>, mut images: ResMut<Assets<Image>>, mut commands: Commands,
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
        // show `cFirstLoad` (row E1k3) before releasing the boot films
        let first_start = host.first_start();
        if !fl.begin(first_start, &mut images) {
            boot.release(first_start);
        }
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
