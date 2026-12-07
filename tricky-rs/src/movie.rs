//! In-app `.MPC` movie player (`cVideoModule` 0x1864a0, `cPS2VideoPlayer` 0x2ba560, row G11a2b).
//!
//! Opens `.MPC` films from `TRICKY_DISC` (falling back to `"DATA/VIDEO/EABIG.MPC"` when a requested path is
//! absent, matching `cPS2VideoPlayer::vf1_2ba560` 0x2ba560), streams MPEG-2 frames via
//! [`tricky_data::video::MpcDecoder`] at the sequence header's frame rate (29.97 fps), plays the decoded EA-XA
//! `SCHl`/`SCDl` audio track on a dedicated `rodio` audio thread, and draws the frame full-screen with skip
//! support (`cVideoModule::vf5_186620` 0x186620).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use bevy::prelude::*;
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use tricky_data::disc::Disc;
use tricky_data::video::{downmix_mpc_audio_stereo, MpcDecoder};

const FALLBACK_MPC: &str = "DATA/VIDEO/EABIG.MPC";

/// Active `.MPC` movie playback state (`cVideoModule` 0x1864a0 / `cPS2VideoPlayer` 0x2ba560).
#[derive(Resource, Default)]
pub struct MoviePlayer {
    decoder: Option<MpcDecoder>,
    texture: Option<Handle<Image>>,
    acc: f32,
    skip_allowed: bool,
    video_done: bool,
    audio_stop: Option<Arc<AtomicBool>>,
    audio_done: Option<Arc<AtomicBool>>,
}

#[derive(Component)]
struct MovieOverlay;

#[derive(Component)]
struct MovieImage;

impl MoviePlayer {
    /// `cVideoModule::vf3_186aa8` 0x186aa8: whether a movie is currently playing.
    pub fn is_playing(&self) -> bool {
        self.decoder.is_some()
    }

    /// `cPS2VideoPlayer::vf1_2ba560` 0x2ba560: open and start playing an `.MPC` movie from `disc_path` on
    /// `TRICKY_DISC` (falling back to `DATA/VIDEO/EABIG.MPC` when missing).
    pub fn play(&mut self, disc_path: &str, skip_allowed: bool, images: &mut Assets<Image>) -> bool {
        self.stop();
        let Ok(iso) = std::env::var("TRICKY_DISC") else {
            return false;
        };
        let Ok(mut disc) = Disc::open(&iso) else {
            return false;
        };
        let file = disc
            .find(disc_path)
            .or_else(|| disc.find(FALLBACK_MPC))
            .cloned();
        let Some(file) = file else {
            return false;
        };
        let Ok(bytes) = disc.read(&file) else {
            return false;
        };
        let mut dec = MpcDecoder::open(bytes);
        let (w, h) = dec.dimensions();
        let first = dec.next_frame();
        let pixels = first
            .as_ref()
            .map(|f| f.rgba.clone())
            .unwrap_or_else(|| vec![0u8; w * h * 4]);
        let img = Image::new(
            Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
            TextureDimension::D2,
            pixels,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        );
        self.texture = Some(images.add(img));
        self.acc = 0.0;
        self.skip_allowed = skip_allowed;
        self.video_done = first.is_none();

        if let Some(aud) = dec.take_audio() {
            let pcm = downmix_mpc_audio_stereo(&aud);
            let rate = aud.rate;
            if !pcm.is_empty() && rate > 0 {
                let stop = Arc::new(AtomicBool::new(false));
                let done = Arc::new(AtomicBool::new(false));
                let stop_t = Arc::clone(&stop);
                let done_t = Arc::clone(&done);
                std::thread::spawn(move || {
                    if let Ok((_stream, handle)) = rodio::OutputStream::try_default() {
                        if let Ok(sink) = rodio::Sink::try_new(&handle) {
                            sink.append(rodio::buffer::SamplesBuffer::new(2, rate, pcm));
                            while !sink.empty() && !stop_t.load(Ordering::Relaxed) {
                                std::thread::sleep(std::time::Duration::from_millis(10));
                            }
                            sink.stop();
                        }
                    }
                    done_t.store(true, Ordering::Relaxed);
                });
                self.audio_stop = Some(stop);
                self.audio_done = Some(done);
            }
        }
        self.decoder = Some(dec);
        true
    }

    /// `VideoPlayer_Close` 0x2ba998: stop audio, release the MPEG-2 decoder, and hide the overlay.
    pub fn stop(&mut self) {
        if let Some(stop) = self.audio_stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
        self.audio_done = None;
        self.decoder = None;
        self.video_done = false;
        self.acc = 0.0;
    }
}

/// Register the `.MPC` movie player resource, overlay UI, and per-frame step system.
pub fn plugin(app: &mut App) {
    app.init_resource::<MoviePlayer>()
        .add_systems(Startup, setup_movie)
        .add_systems(Update, step_movie);
}

fn setup_movie(mut commands: Commands, mut player: ResMut<MoviePlayer>, mut images: ResMut<Assets<Image>>) {
    if let Ok(path) = std::env::var("TRICKY_MOVIE") {
        let p = if path.trim().is_empty() { FALLBACK_MPC } else { path.trim() };
        player.play(p, true, &mut images);
    }
    let handle = player.texture.clone().unwrap_or_default();
    let vis = if player.is_playing() { Visibility::Visible } else { Visibility::Hidden };
    commands
        .spawn((
            MovieOverlay,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::BLACK),
            ZIndex(2000),
            vis,
        ))
        .with_children(|p| {
            p.spawn((
                MovieImage,
                ImageNode::new(handle),
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
            ));
        });
}

/// `cVideoModule::vf5_186620` 0x186620 + `cPS2VideoPlayer::vf3_2ba810` 0x2ba810: advance frames at `fps`,
/// handle skip input, and close when both video and audio finish.
fn step_movie(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    mut player: ResMut<MoviePlayer>,
    mut images: ResMut<Assets<Image>>,
    mut overlay: Query<&mut Visibility, With<MovieOverlay>>,
    mut img_node: Query<&mut ImageNode, With<MovieImage>>,
) {
    if !player.is_playing() {
        for mut v in &mut overlay {
            if *v != Visibility::Hidden {
                *v = Visibility::Hidden;
            }
        }
        return;
    }

    for mut v in &mut overlay {
        if *v != Visibility::Visible {
            *v = Visibility::Visible;
        }
    }
    if let Some(h) = &player.texture {
        for mut n in &mut img_node {
            if n.image != *h {
                n.image = h.clone();
            }
        }
    }

    let skip = player.skip_allowed
        && (keys.just_pressed(KeyCode::Space)
            || keys.just_pressed(KeyCode::Escape)
            || keys.just_pressed(KeyCode::Enter)
            || pads.iter().any(|p| {
                p.just_pressed(GamepadButton::Start) || p.just_pressed(GamepadButton::South)
            }));
    if skip {
        player.stop();
        return;
    }

    let fps = player.decoder.as_ref().map_or(30000.0 / 1001.0, MpcDecoder::fps);
    let step = 1.0 / fps.max(1.0);
    player.acc += time.delta_secs().min(0.1);
    while player.acc >= step && !player.video_done {
        player.acc -= step;
        let next = player.decoder.as_mut().and_then(MpcDecoder::next_frame);
        match next {
            Some(frame) => {
                if let Some(h) = &player.texture {
                    if let Some(img) = images.get_mut(h) {
                        if img.data.as_ref().is_some_and(|d| d.len() == frame.rgba.len()) {
                            img.data = Some(frame.rgba);
                        }
                    }
                }
            }
            None => {
                player.video_done = true;
            }
        }
    }

    let audio_done = player
        .audio_done
        .as_ref()
        .is_none_or(|d| d.load(Ordering::Relaxed));
    if player.video_done && audio_done {
        player.stop();
    }
}
