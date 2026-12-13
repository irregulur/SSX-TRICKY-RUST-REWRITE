//! The terrain patches drawn as the GS blends their two passes (row G8q). Proven (port notes `world.md`, "The
//! patches' colours on screen"):
//! - `PS2Draw_WriteTexState` 0x1c5c88 gives the patch programs (chains 0x30f960, 0x3110f0, 0x312af0, 0x314620) the
//!   vertex colour 0x80 in all four lanes and the GIF tags 0x302e4000 / 0x312e4000 (strips, Gouraud, textured,
//!   alpha blended; context 1 / 2);
//! - the textures are bound with TFX 0 (modulate) and TCC 1 (`texman` bind, TEX0 bit 34): a texel modulated by
//!   0x80 is the stored texel, colour and alpha;
//! - the Bezier draw (vf15 0x1d9f58) sets the blend +0x200 (1): (+0x15, +0x17) = (3, 6), so ALPHA_1 0x44 (the usual
//!   blend; the textures' alpha is 0x80, so the texel) and ALPHA_2 0x81 for the lightmap pass, its texture in slot
//!   1: (Cd − Cs) × As >> 7, with COLCLAMP 1 (`Gfx_ProgramDisplay` 0x1e4288);
//! - so a pixel is (texel − lightmap texel) × the lightmap's alpha / 128, clamped. The textures' colours run to
//!   0x7f; the lightmaps' alpha is 0xff where the light is full (the doubling that brings the snow to white) and
//!   lower in the shade.
//! - both passes run in `patch.wgsl`: the base texture at `in.uv` (`UV_0`) and the lightmap page sampled per pixel,
//!   bilinear, at `in.uv_b` (`UV_1`).
use bevy::asset::{load_internal_asset, weak_handle, RenderAssetUsages};
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::mesh::MeshVertexBufferLayoutRef;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, RenderPipelineDescriptor, ShaderRef, SpecializedMeshPipelineError, TextureDimension,
    TextureFormat,
};

const SHADER: Handle<Shader> = weak_handle!("7b3e9d2a-41c6-4f0e-8a5d-2c9f1e6b8a43");

/// A patch's base texture and lightmap page, stored colours (`Rgba8Unorm` images of the `.ssh`'s own bytes)
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct PatchMaterial {
    #[texture(0)]
    #[sampler(1)]
    pub texture: Option<Handle<Image>>,
    #[texture(2)]
    #[sampler(3)]
    pub lightmap: Option<Handle<Image>>,
}

impl Material for PatchMaterial {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn specialize(
        _: &MaterialPipeline<Self>, descriptor: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// Marks a terrain mesh with the base texture and lightmap page its material is made from
#[derive(Component, Clone)]
pub struct PatchTex(pub Option<Handle<Image>>, pub Option<Handle<Image>>);

pub fn plugin(app: &mut App) {
    load_internal_asset!(app, SHADER, "patch.wgsl", Shader::from_wgsl);
    app.add_plugins(MaterialPlugin::<PatchMaterial>::default()).add_systems(Update, attach);
}

/// Gives each new terrain mesh its material, one per (texture, lightmap page) pair
fn attach(
    mut commands: Commands, q: Query<(Entity, &PatchTex), Added<PatchTex>>, mut mats: ResMut<Assets<PatchMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut fallback_lm: Local<Option<Handle<Image>>>,
    mut made: Local<std::collections::HashMap<(Option<AssetId<Image>>, AssetId<Image>), Handle<PatchMaterial>>>,
) {
    for (e, t) in &q {
        let lm = match &t.1 {
            Some(h) => h.clone(),
            None => fallback_lm.get_or_insert_with(|| {
                let mut img = Image::new_fill(
                    Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                    TextureDimension::D2,
                    &[0, 0, 0, 128],
                    TextureFormat::Rgba8Unorm,
                    RenderAssetUsages::RENDER_WORLD,
                );
                img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::ClampToEdge,
                    address_mode_v: ImageAddressMode::ClampToEdge,
                    mag_filter: ImageFilterMode::Linear,
                    min_filter: ImageFilterMode::Linear,
                    mipmap_filter: ImageFilterMode::Nearest,
                    ..default()
                });
                images.add(img)
            }).clone(),
        };
        let key = (t.0.as_ref().map(|h| h.id()), lm.id());
        let m = made
            .entry(key)
            .or_insert_with(|| mats.add(PatchMaterial { texture: t.0.clone(), lightmap: Some(lm) }))
            .clone();
        commands.entity(e).insert(MeshMaterial3d(m));
    }
}
