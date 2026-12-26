//! Collect the unfiltered local-player uses, then commit the entire fit or none of it.
use super::*;
use crate::dynamic_hair::static_mesh::{self, Cache, FittedPiece, Input};
use nvf_assets::actor::rigid_part_frame;
use fnv_actor::resolve::slot;

type Pieces = HashMap<(usize,usize), FittedPiece>;

fn source<'a>(u: &'a PartUse, s: usize, meshes: &'a Assets<Mesh>) -> Option<&'a Mesh> {
    match u.meshes.get(s)?.as_ref() {
        Some(h) => meshes.get(h),
        None => Some(u.part.shapes.get(s)?.cpu.as_ref()),
    }
}

fn rigid(u: &PartUse, skel: &PreparedSkeleton, head: usize, s: usize) -> Option<Mat4> {
    let shape = u.part.shapes.get(s)?;
    if shape.cap || shape.skin.is_some() || u.by_ancestor || u.hidden_indices.contains(&s)
        || skel.by_name.get(u.part.attach_bone()) != Some(&head) { return None; }
    let local = rigid_part_frame(skel, head, &u.part) * shape.transform;
    let matrix = Transform::from_matrix(Mat4::from(local)).to_matrix();
    (matrix.is_finite() && matrix.determinant().abs() > 1e-8).then_some(matrix)
}

fn named(shape: &PartShape, name: &str) -> bool {
    shape.name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(name))
}

pub(super) fn prepare(cache: &mut Cache, a: &Appearance, skel: &PreparedSkeleton,
    ctx: &mut ActorCtx, uses: &mut [PartUse], indices: &[usize], slots: &[u32]) -> Pieces {
    cache.has_hat = a.hat;
    if !cache.enabled { return Pieces::new(); }
    let trace = hair_probe::enabled();
    let blocked = |why: &str| {
        if trace { info!("hair fit stock reason={why}"); }
        Pieces::new()
    };
    let coverage = indices.iter().enumerate().filter(|&(_,&k)| a.parts[k].role == "armor")
        .fold(0, |bits,(i,_)| bits | slots[i]);
    if !a.parts.iter().any(|p| p.role == "hair") {
        return blocked(if coverage & slot::HEAD != 0 { "covered head" }
            else if !a.hat && coverage & slot::HAIR != 0 { "replacement hair" }
            else { "no resolved hair" });
    }
    if !a.hat { return blocked("no hat"); }
    let mut gear = indices.iter().enumerate().filter(|&(i,&k)|
        a.parts[k].role == "armor" && slots[i] & (slot::HEAD | slot::HAIR | slot::HAT | 0x200) != 0);
    let Some((cap,_)) = gear.next() else { return blocked("missing headwear"); };
    if gear.next().is_some() { return blocked("conflicting headwear"); }
    // Hat + Hair still selects a hair variant. Hair alone may represent a wig.
    if !eligible(slots[cap]) { return blocked("unsupported headwear"); }
    let start = std::time::Instant::now();
    let Some(result) = candidate(cache, a, skel, ctx, uses, indices, cap) else {
        return blocked("incomplete or unsafe geometry");
    };
    if trace { info!("hair fit committed pieces={} elapsed_us={}", result.len(),start.elapsed().as_micros()); }
    result
}

fn eligible(mask: u32) -> bool {
    mask & slot::HAT != 0 && mask & slot::HEAD == 0
}

fn candidate(cache: &mut Cache, a: &Appearance, skel: &PreparedSkeleton, ctx: &mut ActorCtx,
    uses: &mut [PartUse], indices: &[usize], cap: usize) -> Option<Pieces> {
    let head = *skel.by_name.get("Bip01 Head")?;
    let head_inv = Mat4::from(*skel.bind_world.get(head)?).inverse();
    let scale = a.race_height as f32;
    if !head_inv.is_finite() || !scale.is_finite() || scale <= 0. { return None; }
    let mut input = Input { scale, ..default() };
    let meshes = &ctx.models.meshes;
    let mut parts = Vec::new();
    let mut hair_parts = 0;
    for (i,&k) in indices.iter().enumerate() {
        let u = &uses[i];
        let role = a.parts[k].role.as_str();
        if role == "hair" {
            hair_parts += 1;
            // Stock hides NoHat, even on a mesh with no alternate. Include visible
            // unnamed sections but never substitute a lone Hat variant for full hair.
            let has = |name| u.part.shapes.iter().any(|s| named(s, name));
            if has("Hat") && !has("NoHat") { return None; }
            if has("NoHat") && !u.hidden_shapes.iter().any(|n| n.eq_ignore_ascii_case("NoHat")) {
                return None;
            }
        } else if role != "head:head" && i != cap { continue; }
        for (j,shape) in u.part.shapes.iter().enumerate() {
            if shape.cap || u.hidden_indices.contains(&j) { continue; }
            if role == "hair" && named(shape,"Hat") { continue; }
            if !(role == "hair" && named(shape,"NoHat")) && u.hidden_shapes.iter().any(|n| named(shape,n)) { continue; }
            let mesh = source(u,j,meshes)?;
            if role == "head:head" || (i == cap && shape.skin.is_some()) {
                let (binds, names) = shape.skin.as_ref()?;
                // Hats exported as skin can be just as rigid as attached shapes.
                // A moving joint would invalidate this static head-relative shell.
                if i == cap && !names.iter().all(|n| skel.by_name.get(n) == Some(&head)) {
                    return None;
                }
                let poses = ctx.models.bindposes.get(binds)?;
                let palette = names.iter().enumerate().map(|(idx,name)| {
                    let bone = *skel.by_name.get(name)?;
                    Some(head_inv * Mat4::from(*skel.bind_world.get(bone)?) * *poses.get(idx)?)
                }).collect::<Option<Vec<_>>>()?;
                let surface = static_mesh::scalp(mesh, &palette)?;
                if i == cap {
                    input.cap.append(surface);
                } else {
                    if !input.scalp.vertices.is_empty() { return None; }
                    input.scalp = surface;
                }
                continue;
            }
            let matrix = rigid(u,skel,head,j)?;
            let points = static_mesh::positions(mesh)?;
            let transformed = points.iter().map(|&v| matrix.transform_point3(Vec3::from(v)));
            if i == cap {
                input.cap.append(crate::dynamic_hair::fit::Surface {
                    vertices: transformed.collect(),
                    triangles: static_mesh::triangles(mesh)?,
                });
            } else {
                let begin = input.hair.len();
                if begin + points.len() > 60_000 { return None; }
                input.hair.extend(transformed);
                input.parts.push((matrix,points.len()));
                parts.push((i,j,matrix.inverse(),begin..input.hair.len()));
            }
        }
    }
    if parts.is_empty() || hair_parts != a.parts.iter().filter(|p| p.role == "hair").count() { return None; }
    let (fit,cached) = cache.resolve(input)?;
    let mut outputs = Vec::new();
    for (i,j,local,range) in parts {
        let (mesh,state) = static_mesh::bake(source(&uses[i],j,meshes)?, local,
            &fit.points[range.clone()], &fit.pins[range])?;
        outputs.push((i,j,mesh,state));
    }
    if hair_probe::enabled() {
        let loose = fit.pins.iter().filter(|&&w| w == 0.).count();
        info!("hair fit valid cached={cached} vertices={} covered={} moved={} loose={loose} peak={:.4}",
            fit.points.len(),fit.covered,fit.moved,fit.peak);
    }
    // No allocation in Assets or visibility changes until every section has passed.
    let mut result = Pieces::new();
    for (i,j,mesh,state) in outputs {
        let u = &mut uses[i];
        let handle = ctx.models.meshes.add(mesh);
        let original = u.meshes[j].replace(handle.clone()).unwrap_or_else(|| u.part.shapes[j].mesh.clone());
        if result.keys().all(|&(p,_)| p != i) {
            u.hidden_shapes.retain(|n| !n.eq_ignore_ascii_case("NoHat"));
            u.hidden_shapes.push("Hat".into());
        }
        result.insert((i,j), FittedPiece { original, handle, state });
    }
    Some(result)
}
