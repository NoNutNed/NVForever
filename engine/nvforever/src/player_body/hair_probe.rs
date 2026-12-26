//! Local, read-only third-person rig snapshot. Enable with NVF_HAIR_PROBE=1.
use super::*;
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use nvf_assets::actor::{SpawnedActor, rigid_part_frame};

pub(super) fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("NVF_HAIR_PROBE").as_deref() == Ok("1"))
}

#[derive(Component)]
struct Snapshot {
    head: Entity,
    shapes: Vec<Sample>,
}

struct Sample {
    key: (usize, usize),
    entity: Option<Entity>,
    hidden_local: Option<Mat4>,
    mesh: Handle<Mesh>,
    cpu: Option<Arc<Mesh>>,
}

pub(super) fn install(app: &mut App) {
    if enabled() {
        app.add_systems(PostUpdate, measure.after(bevy::transform::TransformSystems::Propagate));
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn capture(commands: &mut Commands, a: &Appearance, skel: &PreparedSkeleton,
    spawned: &SpawnedActor, uses: &[PartUse], indices: &[usize], hide: &[Vec<bool>], slots: &[u32]) {
    let root = spawned.root;
    let Some(&head) = skel.by_name.get("Bip01 Head") else {
        warn!("hair probe {root:?} missing head");
        return;
    };
    let mut shapes = Vec::new();
    info!("hair probe {root:?} race_scale={} hat={} resolved_hair={}", a.race_height, a.hat,
        a.parts.iter().any(|p| p.role == "hair"));
    for (i, u) in uses.iter().enumerate() {
        let p = &a.parts[indices[i]];
        let hair = p.role == "hair";
        if !(hair || p.role.starts_with("head") || slots[i] & HEAD_SLOTS != 0 || hide[i].iter().any(|h| *h)) {
            continue;
        }
        let bone = skel.by_name.get(u.part.attach_bone()).copied();
        info!("hair probe {root:?} part={i} source={} role={} form={} model={} slots={:#x} attach={} nif_root={:?}",
            indices[i], p.role, p.form, p.model, slots[i], u.part.attach_bone(), u.part.root);
        for (j, s) in u.part.shapes.iter().enumerate() {
            let name = s.name.as_deref().unwrap_or("");
            let excluded = u.hidden_indices.contains(&j);
            let filtered = u.hidden_shapes.iter().any(|h| h.eq_ignore_ascii_case(name));
            let entity = spawned.drawn.iter().zip(&spawned.part_of).zip(&spawned.shape_of)
                .find_map(|((&e,&pi),&si)| (pi == i && si == j).then_some(e));
            let override_mesh = u.meshes.get(j).and_then(Option::as_ref);
            // Only reverse the stock name filter. Unnamed companions remain independent.
            let full = hair && !excluded && !s.cap && !u.by_ancestor && bone == Some(head)
                && s.skin.is_none() && !name.eq_ignore_ascii_case("Hat")
                && (entity.is_some() || (a.hat && filtered && name.eq_ignore_ascii_case("NoHat")));
            info!("hair probe {root:?} shape={i}/{j} name={name:?} entity={entity:?} excluded={excluded} filtered={filtered} head_visibility={} cap={} skin={:?} vertices={} override={} full_candidate={full} transform={:?}",
                hide[i][j], s.cap, s.skin.as_ref().map(|(_,b)| b), s.cpu.try_attribute(Mesh::ATTRIBUTE_POSITION).map_or(0, |v| v.len()), override_mesh.is_some(), s.transform);
            if s.cap || (entity.is_none() && !full) { continue; }
            let hidden_local = entity.is_none().then(|| {
                let local = rigid_part_frame(skel, head, &u.part) * s.transform;
                Transform::from_matrix(Mat4::from(local)).to_matrix()
            });
            shapes.push(Sample { key:(i,j), entity, hidden_local,
                mesh: override_mesh.unwrap_or(&s.mesh).clone(),
                cpu: override_mesh.is_none().then(|| s.cpu.clone()) });
        }
    }
    commands.entity(root).insert(Snapshot { head:spawned.nodes[head], shapes });
}

fn measure(mut commands: Commands, snapshots: Query<(Entity, &Snapshot)>,
    globals: Query<&GlobalTransform>, skins: Query<&SkinnedMesh>,
    meshes: Res<Assets<Mesh>>, binds: Res<Assets<SkinnedMeshInverseBindposes>>) {
    for (root, snapshot) in &snapshots {
        commands.entity(root).remove::<Snapshot>();
        let Ok(head) = globals.get(snapshot.head) else {
            warn!("hair probe {root:?} missing propagated head");
            continue;
        };
        let inv = head.to_matrix().inverse();
        for sample in &snapshot.shapes {
            let result = bounds(sample, inv, &globals, &skins, &meshes, &binds);
            info!("hair probe {root:?} head_local {:?} bounds_and_max_skin_delta={result:?}", sample.key);
        }
    }
}

fn bounds(sample: &Sample, inv: Mat4, globals: &Query<&GlobalTransform>, skins: &Query<&SkinnedMesh>,
    meshes: &Assets<Mesh>, binds: &Assets<SkinnedMeshInverseBindposes>) -> Option<(Vec3, Vec3, Option<f32>)> {
    // Render-only meshes lose their main-world attributes after extraction.
    // Prefer the retained CPU copy only for unmodified geometry.
    let mesh = sample.cpu.as_deref().or_else(|| meshes.get(&sample.mesh))?;
    let VertexAttributeValues::Float32x3(points) = mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()? else { return None };
    let local = match sample.entity {
        Some(e) => inv * globals.get(e).ok()?.to_matrix(),
        None => sample.hidden_local?,
    };
    let skin = if let Some(s) = sample.entity.and_then(|e| skins.get(e).ok()) {
        let VertexAttributeValues::Uint16x4(ids) = mesh.try_attribute(Mesh::ATTRIBUTE_JOINT_INDEX).ok()? else { return None };
        let VertexAttributeValues::Float32x4(weights) = mesh.try_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT).ok()? else { return None };
        let poses = binds.get(&s.inverse_bindposes)?;
        let palette = s.joints.iter().enumerate().map(|(i,&e)|
            Some(inv * globals.get(e).ok()?.to_matrix() * *poses.get(i)?)
        ).collect::<Option<Vec<_>>>()?;
        Some((ids, weights, palette))
    } else { None };
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    let mut delta = 0_f32;
    // Multipart meshes can share a vertex array but draw disjoint triangles.
    let indices = mesh.try_indices_option().ok()?;
    let mut used = vec![indices.is_none(); points.len()];
    if let Some(indices) = indices {
        for i in indices.iter() { *used.get_mut(i)? = true; }
    }
    for (i, &xyz) in points.iter().enumerate() {
        if !used[i] { continue; }
        let v = Vec3::from(xyz);
        let rigid = local.transform_point3(v);
        let point = if let Some((ids, weights, palette)) = &skin {
            let mut p = Vec3::ZERO;
            for (&id, &w) in ids.get(i)?.iter().zip(weights.get(i)?) {
                if w != 0.0 { p += palette.get(id as usize)?.transform_point3(v) * w; }
            }
            delta = delta.max(p.distance(rigid));
            p
        } else { rigid };
        if !point.is_finite() || !rigid.is_finite() { return None; }
        lo = lo.min(point);
        hi = hi.max(point);
    }
    (lo.is_finite()).then_some((lo,hi,skin.map(|_| delta)))
}
