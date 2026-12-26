//! Reversible mesh ownership for the local third-person rig. Static fitting and motion are independent.
use bevy::{asset::RenderAssetUsages, mesh::VertexAttributeValues, prelude::*};
use std::sync::Arc;

#[path = "dynamic_hair/geometry.rs"]
mod geometry;
#[path = "dynamic_hair/solver.rs"]
mod solver;
#[path = "dynamic_hair/motion.rs"]
mod motion;
pub(crate) use motion::{Driver, Paused};
use geometry::Geometry;

#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Options {
    pub headwear: bool,
    pub motion: bool,
    pub strength: u16,
}

impl Default for Options {
    fn default() -> Self {
        Self { headwear: false, motion: false, strength: 100 }
    }
}

impl Options {
    fn enabled(self) -> bool {
        self.headwear || self.motion
    }
}

// The root entity includes its generation. Never transfer state to a replacement rig.
#[derive(Component)]
pub(crate) struct Piece {
    root: Entity,
    layer: Option<Entity>,
    original: Handle<Mesh>,
    cpu: Option<Arc<Mesh>>,
    live: Option<Private>,
    failed: bool,
    dirty: bool,
}

struct Private {
    handle: Handle<Mesh>,
    scale: Vec3,
    geometry: Geometry,
}

impl Piece {
    pub(crate) fn new(root: Entity, layer: Option<Entity>, original: Handle<Mesh>, cpu: Option<Arc<Mesh>>) -> Self {
        Self { root, layer, original, cpu, live: None, failed: false, dirty: false }
    }
}

pub(crate) fn install(app: &mut App) {
    app.init_resource::<Options>().init_resource::<Paused>().add_systems(PostUpdate, (
        sync, motion::animate.after(sync).after(bevy::transform::TransformSystems::Propagate),
    ));
}

fn clone_mesh(source: &Mesh) -> Option<(Mesh, Geometry)> {
    let VertexAttributeValues::Float32x3(points) = source.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()? else {
        return None;
    };
    // Preserve authored shading. Reject incomplete attributes instead of regenerating them.
    for attr in [Mesh::ATTRIBUTE_NORMAL, Mesh::ATTRIBUTE_TANGENT] {
        if let Some(values) = source.try_attribute_option(attr).ok()? {
            if values.len() != points.len() { return None; }
        }
    }
    if let Some(indices) = source.try_indices_option().ok()? {
        if indices.iter().any(|i| i >= points.len()) { return None; }
    }
    let geometry = Geometry::new(points)?;
    let mut mesh = source.clone();
    mesh.asset_usage |= RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD;
    Some((mesh, geometry))
}

fn sync(
    options: Res<Options>,
    mut pieces: Query<(Entity, &mut Piece)>,
    roots: Query<&Transform>,
    mut draws: Query<&mut Mesh3d>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut events: MessageReader<AssetEvent<Mesh>>,
    mut was_on: Local<bool>,
) {
    let on = options.enabled();
    if !on && !*was_on { return; }
    *was_on = on;
    let trace = tracing_enabled();
    if trace && options.is_changed() {
        info!("dynamic hair options headwear={} motion={} strength={}", options.headwear, options.motion, options.strength);
    }
    // Asset edits are infrequent. Only changes to the original invalidate the copy.
    for event in events.read() {
        if let AssetEvent::Modified { id } = event {
            for (_, mut piece) in &mut pieces {
                if piece.original.id() == *id {
                    piece.cpu = None;
                    piece.failed = false;
                    piece.dirty = true;
                }
            }
        }
    }
    for (primary, mut piece) in &mut pieces {
        let scale = roots.get(piece.root).ok().map(|t| t.scale)
            .filter(|s| s.is_finite() && s.abs().min_element() > 0.0);
        let entities = [Some(primary), piece.layer];
        let expected = piece.live.as_ref().map_or(&piece.original, |p| &p.handle);
        let owns_all = entities.iter().flatten().all(|&e| draws.get(e).is_ok_and(|m| m.0 == *expected));
        if piece.live.as_ref().is_some_and(|p| !on || piece.dirty || !owns_all || Some(p.scale) != scale || !meshes.contains(&p.handle)) {
            let live = piece.live.take().unwrap();
            for &e in entities.iter().flatten() {
                if let Ok(mut draw) = draws.get_mut(e) {
                    if draw.0 == live.handle { draw.0 = piece.original.clone(); }
                }
            }
            if trace { info!("dynamic hair restore root={:?} shape={primary:?}", piece.root); }
            // Dropping the last strong handle lets Bevy retire the private asset, also on despawn.
        }
        if !on { piece.failed = false; continue; }
        let Some(scale) = scale else { continue };
        if !owns_all || piece.live.is_some() || piece.failed { continue; }
        // The ordinary render-only mesh may have been extracted already. A FaceGen
        // override must always use its own positions, never the raw part's CPU copy.
        let source = meshes.get(&piece.original).filter(|m| m.try_attribute(Mesh::ATTRIBUTE_POSITION).is_ok())
            .or(piece.cpu.as_deref());
        let Some((mesh, geometry)) = source.and_then(clone_mesh) else {
            piece.failed = true;
            warn!("dynamic hair: no readable geometry for {primary:?}, keeping stock mesh");
            continue;
        };
        piece.dirty = false;
        let handle = meshes.add(mesh);
        for &e in entities.iter().flatten() {
            draws.get_mut(e).unwrap().0 = handle.clone();
        }
        piece.live = Some(Private { handle, scale, geometry });
        if trace {
            let live = piece.live.as_ref().unwrap();
            info!("dynamic hair clone root={:?} shape={primary:?} layer={:?} original={:?} private={:?} vertices={} rest={}",
                piece.root, piece.layer, piece.original.id(), live.handle.id(), live.geometry.positions.len(), live.geometry.at_rest());
        }
    }
}

fn tracing_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("NVF_HAIR_PROBE").as_deref() == Ok("1"))
}

#[cfg(test)]
#[path = "dynamic_hair/tests.rs"]
mod tests;

#[path = "dynamic_hair/fit.rs"]
pub(crate) mod fit;
#[path = "dynamic_hair/static_mesh.rs"]
pub(crate) mod static_mesh;
