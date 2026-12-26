//! One bounded cache of the most recent successful head-space fit.
use super::{clone_mesh, fit, Geometry};
use bevy::{mesh::{PrimitiveTopology, VertexAttributeValues}, prelude::*};

#[derive(PartialEq, Default)]
pub(crate) struct Input {
    pub scale: f32,
    pub scalp: fit::Surface,
    pub cap: fit::Surface,
    pub hair: Vec<Vec3>,
    pub parts: Vec<(Mat4, usize)>,
}

#[derive(Default)]
pub(crate) struct Cache {
    pub enabled: bool,
    pub has_hat: bool,
    last: Option<Box<(Input,fit::Fit)>>,
}

impl Cache {
    pub fn switch(&mut self, enabled: bool) -> bool {
        let rebuild = self.enabled != enabled && self.has_hat;
        if !enabled { self.last = None; }
        self.enabled = enabled;
        rebuild
    }

    pub fn resolve(&mut self, input: Input) -> Option<(&fit::Fit, bool)> {
        let hit = self.last.as_ref().is_some_and(|old| old.0 == input);
        if !hit {
            let fitted = fit::fit(&input.scalp, &input.cap, &input.hair)?;
            self.last = Some(Box::new((input,fitted)));
        }
        Some((&self.last.as_ref()?.1, hit))
    }
}

pub(crate) fn positions(mesh: &Mesh) -> Option<&[[f32;3]]> {
    let VertexAttributeValues::Float32x3(points) = mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()? else { return None };
    (!points.is_empty() && points.len() <= 150_000).then_some(points)
}

pub(crate) fn triangles(mesh: &Mesh) -> Option<Vec<[usize;3]>> {
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList { return None; }
    let n = positions(mesh)?.len();
    let indices: Vec<_> = match mesh.try_indices_option().ok()? {
        Some(ids) if ids.len() <= 450_000 => ids.iter().collect(),
        Some(_) => return None,
        None => (0..n).collect(),
    };
    if indices.is_empty() || indices.len()%3 != 0 || indices.iter().any(|&i| i >= n) { return None; }
    Some(indices.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect())
}

pub(crate) fn scalp(mesh: &Mesh, palette: &[Mat4]) -> Option<fit::Surface> {
    let VertexAttributeValues::Uint16x4(ids) = mesh.try_attribute(Mesh::ATTRIBUTE_JOINT_INDEX).ok()? else { return None };
    let VertexAttributeValues::Float32x4(weights) = mesh.try_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT).ok()? else { return None };
    let mut vertices = Vec::new();
    for (i,&point) in positions(mesh)?.iter().enumerate() {
        let mut sum = 0.;
        let mut pos = Vec3::ZERO;
        for (&id,&w) in ids.get(i)?.iter().zip(weights.get(i)?) {
            if !w.is_finite() || w < 0. { return None; }
            if w > 0. { pos += palette.get(id as usize)?.transform_point3(point.into()) * w; }
            sum += w;
        }
        if (sum-1.).abs() > 0.02 { return None; }
        vertices.push(pos);
    }
    Some(fit::Surface { vertices, triangles: triangles(mesh)? })
}

// A fitted rigid draw owns its rest data until that rig is replaced. Both material
// layers use the same handle. Changing the fitting switch rebuilds the capped rig.
#[derive(Component)]
pub(crate) struct FittedPiece {
    pub original: Handle<Mesh>,
    pub handle: Handle<Mesh>,
    pub state: Geometry,
}

pub(crate) fn bake(source: &Mesh, local: Mat4, points: &[Vec3], pins: &[f32]) -> Option<(Mesh,Geometry)> {
    let (mut mesh,mut state) = clone_mesh(source)?;
    if points.len()!=state.authored.len() || pins.len()!=points.len() || !local.is_finite() { return None; }
    state.pins.copy_from_slice(pins);
    for (i,(&p, &pin)) in points.iter().zip(pins).enumerate() {
        if !(0.0..=1.0).contains(&pin) { return None; }
        let pos = local.transform_point3(p);
        if !pos.is_finite() { return None; }
        if pin != 0. { state.fitted[i] = pos.to_array(); }
    }
    state.positions.clone_from(&state.fitted);
    // Rotate the original shading basis with the card. Preserve the authored normals
    // and tangent handedness on double-sided cards and degenerate faces.
    let mut old = vec![Vec3::ZERO; points.len()];
    let mut new = old.clone();
    for tri in triangles(source)? {
        let normal = |v: &[[f32;3]]| {
            let [a,b,c] = tri.map(|i| Vec3::from(v[i]));
            (b-a).cross(c-a)
        };
        let a = normal(&state.authored);
        let b = normal(&state.fitted);
        for i in tri { old[i] += a; new[i] += b; }
    }
    let rotate = |i: usize, v: Vec3| {
        match (old[i].try_normalize(), new[i].try_normalize()) {
            (Some(a),Some(b)) if a.dot(b) > -0.9999 => Quat::from_rotation_arc(a,b)*v,
            _ => v,
        }
    };
    if let Some(VertexAttributeValues::Float32x3(ns)) = mesh.try_attribute_mut_option(Mesh::ATTRIBUTE_NORMAL).ok()? {
        for (i,n) in ns.iter_mut().enumerate() {
            let v = rotate(i,(*n).into());
            if !v.is_finite() { return None; }
            *n = v.to_array();
        }
    }
    if let Some(VertexAttributeValues::Float32x4(ts)) = mesh.try_attribute_mut_option(Mesh::ATTRIBUTE_TANGENT).ok()? {
        for (i,t) in ts.iter_mut().enumerate() {
            let v = rotate(i,Vec3::new(t[0],t[1],t[2]));
            if !v.is_finite() { return None; }
            *t = [v.x,v.y,v.z,t[3]];
        }
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, state.fitted.clone());
    mesh.final_aabb = None;
    Some((mesh,state))
}
