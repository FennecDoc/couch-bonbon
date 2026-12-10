//! Full-frame comfort pass (D-007): gamma, brightness cap, night dimming and blue-light
//! reduction, applied **after the UI pass** so menus and HUDs are filtered too.
//!
//! The pass is attached to the last camera rendering to each window (highest `order`),
//! and is skipped when all values are neutral.

use bevy::{
    asset::{embedded_asset, load_embedded_asset},
    camera::RenderTarget,
    core_pipeline::{
        FullscreenShader,
        schedule::{Core2d, Core3d},
        upscaling::upscaling,
    },
    platform::collections::HashMap,
    prelude::*,
    render::{
        Render, RenderApp, RenderStartup, RenderSystems,
        extract_component::{
            ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin, UniformComponentPlugin,
        },
        render_resource::{
            binding_types::{sampler, texture_2d, uniform_buffer},
            *,
        },
        renderer::{RenderContext, RenderDevice, ViewQuery},
        view::{ResolvedCompositingSpace, ViewTarget},
    },
    ui_render::ui_pass,
};

use crate::settings::Comfort;

/// Per-camera comfort parameters, extracted to the render world.
#[derive(Component, Clone, Copy, Debug, PartialEq, ExtractComponent, ShaderType)]
#[extract_app(RenderApp)]
pub struct ComfortUniform {
    /// x = gamma, y = brightness cap, z = night dim, w = blue-light reduction.
    pub params: Vec4,
}

impl ComfortUniform {
    pub const NEUTRAL: Self = Self { params: Vec4::new(1.0, 1.0, 0.0, 0.0) };

    pub fn from_settings(s: &couch_contract::ComfortSettings) -> Self {
        Self { params: Vec4::new(s.gamma, s.brightness_cap, s.night_dim, s.blue_light) }
    }

    pub fn is_neutral(&self) -> bool {
        (self.params - Self::NEUTRAL.params).abs().max_element() < 1e-4
    }
}

/// Marker: this camera received the comfort pass from [`ComfortPassPlugin`].
#[derive(Component)]
pub struct ComfortPassTarget;

pub struct ComfortPassPlugin;

impl Plugin for ComfortPassPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/comfort.wgsl");
        app.add_plugins((
            ExtractComponentPlugin::<ComfortUniform>::default(),
            UniformComponentPlugin::<ComfortUniform>::default(),
        ))
        .add_systems(PostUpdate, assign_comfort_cameras);

        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .add_systems(RenderStartup, init_pipeline)
            .add_systems(Render, prepare_bind_groups.in_set(RenderSystems::PrepareBindGroups))
            .add_systems(Core3d, comfort_pass.after(ui_pass).before(upscaling))
            .add_systems(Core2d, comfort_pass.after(ui_pass).before(upscaling));
    }
}

/// Keep exactly one comfort camera per window: the one with the highest order.
fn assign_comfort_cameras(
    mut commands: Commands,
    comfort: Res<Comfort>,
    cameras: Query<(Entity, &Camera, &RenderTarget, Option<&ComfortUniform>)>,
) {
    let uniform = ComfortUniform::from_settings(&comfort.settings);
    let mut best: HashMap<Entity, (isize, Entity)> = HashMap::default();
    for (entity, camera, target, _) in &cameras {
        if !camera.is_active {
            continue;
        }
        if let RenderTarget::Window(w) = target {
            let key = match w {
                bevy::window::WindowRef::Entity(e) => *e,
                bevy::window::WindowRef::Primary => Entity::PLACEHOLDER,
            };
            let order = camera.order;
            if best.get(&key).is_none_or(|(o, _)| order >= *o) {
                best.insert(key, (order, entity));
            }
        }
    }
    for (entity, _, _, current) in &cameras {
        let chosen = best.values().any(|(_, e)| *e == entity);
        match (chosen, current) {
            (true, Some(c)) if *c == uniform => {}
            (true, _) => {
                commands.entity(entity).insert((uniform, ComfortPassTarget));
            }
            (false, Some(_)) => {
                commands.entity(entity).remove::<(ComfortUniform, ComfortPassTarget)>();
            }
            (false, None) => {}
        }
    }
}

#[derive(Resource)]
struct ComfortPipeline {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    shader: Handle<Shader>,
    vertex: VertexState,
    /// One pipeline per main-texture format, created on demand.
    /// Keyed by (main texture format, values are sRGB-encoded).
    pipelines: HashMap<(TextureFormat, bool), CachedRenderPipelineId>,
}

impl ComfortPipeline {
    fn queue(&self, cache: &PipelineCache, format: TextureFormat, encoded: bool) -> CachedRenderPipelineId {
        let entry_point = if encoded { "fragment_encoded" } else { "fragment_linear" };
        info!("comfort pass: pipeline for {format:?} ({entry_point})");
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some(format!("couch_comfort_pipeline_{format:?}").into()),
            layout: vec![self.layout.clone()],
            vertex: self.vertex.clone(),
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                entry_point: Some(entry_point.into()),
                targets: vec![Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL })],
                ..default()
            }),
            ..default()
        })
    }
}

/// The main texture holds sRGB-encoded values when the view composites in sRGB space
/// (Bevy's default); linear otherwise. Oklab compositing is treated as linear (approximate).
fn pipeline_key(target: &ViewTarget, space: Option<&ResolvedCompositingSpace>) -> (TextureFormat, bool) {
    let encoded = matches!(ResolvedCompositingSpace::space(space), Some(bevy::camera::CompositingSpace::Srgb));
    (target.main_texture_format(), encoded)
}

#[derive(Component)]
struct ComfortBindGroups {
    a: (TextureViewId, BindGroup),
    b: (TextureViewId, BindGroup),
}

fn init_pipeline(
    mut commands: Commands,
    render_device: Res<RenderDevice>,
    asset_server: Res<AssetServer>,
    fullscreen_shader: Res<FullscreenShader>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "couch_comfort_bind_group_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
                uniform_buffer::<ComfortUniform>(true),
            ),
        ),
    );
    let sampler = render_device.create_sampler(&SamplerDescriptor::default());
    let shader = load_embedded_asset!(asset_server.as_ref(), "shaders/comfort.wgsl");
    commands.insert_resource(ComfortPipeline {
        layout,
        sampler,
        shader,
        vertex: fullscreen_shader.to_vertex_state(),
        pipelines: HashMap::default(),
    });
}

fn prepare_bind_groups(
    mut commands: Commands,
    mut views: Query<
        (Entity, &ViewTarget, Option<&ResolvedCompositingSpace>, Option<&mut ComfortBindGroups>),
        With<ComfortUniform>,
    >,
    pipeline: Option<ResMut<ComfortPipeline>>,
    pipeline_cache: Res<PipelineCache>,
    uniforms: Res<ComponentUniforms<ComfortUniform>>,
    render_device: Res<RenderDevice>,
) {
    let Some(mut pipeline) = pipeline else { return };
    for (_, target, space, _) in &views {
        let key = pipeline_key(target, space);
        if !pipeline.pipelines.contains_key(&key) {
            let id = pipeline.queue(&pipeline_cache, key.0, key.1);
            pipeline.pipelines.insert(key, id);
        }
    }
    let Some(binding) = uniforms.uniforms().binding() else { return };
    let make = |texture: &TextureView| {
        (
            texture.id(),
            render_device.create_bind_group(
                "couch_comfort_bind_group",
                &pipeline_cache.get_bind_group_layout(&pipeline.layout),
                &BindGroupEntries::sequential((texture, &pipeline.sampler, binding.clone())),
            ),
        )
    };
    for (entity, target, _, existing) in &mut views {
        let a = target.main_texture_view();
        let b = target.main_texture_other_view();
        match existing {
            Some(mut groups) => {
                if groups.a.0 != a.id() {
                    groups.a = make(a);
                }
                if groups.b.0 != b.id() {
                    groups.b = make(b);
                }
            }
            None => {
                commands.entity(entity).insert(ComfortBindGroups { a: make(a), b: make(b) });
            }
        }
    }
}

fn comfort_pass(
    view: ViewQuery<(
        &ViewTarget,
        Option<&ResolvedCompositingSpace>,
        &ComfortUniform,
        &DynamicUniformIndex<ComfortUniform>,
        &ComfortBindGroups,
    )>,
    pipeline: Option<Res<ComfortPipeline>>,
    pipeline_cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let Some(pipeline) = pipeline else { return };
    let (target, space, uniform, index, groups) = view.into_inner();
    if uniform.is_neutral() {
        return;
    }
    let Some(&id) = pipeline.pipelines.get(&pipeline_key(target, space)) else { return };
    let Some(render_pipeline) = pipeline_cache.get_render_pipeline(id) else { return };

    let post = target.post_process_write();
    let (_, bind_group) = if groups.a.0 == post.source.id() { &groups.a } else { &groups.b };
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("couch_comfort_pass"),
        color_attachments: &[Some(RenderPassColorAttachment {
            view: post.destination,
            depth_slice: None,
            resolve_target: None,
            ops: Operations::default(),
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(render_pipeline);
    pass.set_bind_group(0, bind_group, &[index.index()]);
    pass.draw(0..3, 0..1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_are_neutral() {
        assert!(ComfortUniform::from_settings(&Default::default()).is_neutral());
        let s = couch_contract::ComfortSettings { night_dim: 0.2, ..Default::default() };
        assert!(!ComfortUniform::from_settings(&s).is_neutral());
    }
}
