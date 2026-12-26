//! Static fitting in Bip01 Head coordinates (X up, Y/Z radial).
//! [design] See HeadwearFit.h in the supplied headwear port for the radial model.
use bevy::math::Vec3;
use std::f32::consts::TAU;

#[derive(PartialEq, Default)]
pub(crate) struct Surface {
    pub vertices: Vec<Vec3>,
    pub triangles: Vec<[usize; 3]>,
}

impl Surface {
    pub(crate) fn append(&mut self, other: Self) {
        let base = self.vertices.len();
        self.vertices.extend(other.vertices);
        self.triangles.extend(other.triangles.into_iter().map(|t| t.map(|i| base + i)));
    }
}

#[derive(Clone, Copy)]
struct Triangle(Vec3, Vec3, Vec3);

struct Node {
    min: Vec3,
    max: Vec3,
    start: usize,
    end: usize,
    children: Option<Box<[Node; 2]>>,
}

impl Node {
    fn build(tris: &mut [Triangle], start: usize) -> Self {
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = -min;
        for &Triangle(a,b,c) in tris.iter() {
            min = min.min(a).min(b).min(c);
            max = max.max(a).max(b).max(c);
        }
        let end = start + tris.len();
        let children = if tris.len() > 8 {
            let extent = max-min;
            let axis = if extent.x >= extent.y.max(extent.z) { 0 } else if extent.y >= extent.z { 1 } else { 2 };
            let mid = tris.len()/2;
            let key = |t: &Triangle| t.0[axis] + t.1[axis] + t.2[axis];
            tris.select_nth_unstable_by(mid, |a,b| key(a).total_cmp(&key(b)));
            let (left, right) = tris.split_at_mut(mid);
            Some(Box::new([Self::build(left, start), Self::build(right, start+mid)]))
        } else { None };
        Self { min, max, start, end, children }
    }

    fn trace(&self, tris: &[Triangle], o: Vec3, d: Vec3, hits: &mut (f32, f32)) {
        let (mut lo, mut hi) = (0.001_f32, 64_f32);
        for i in 0..3 {
            if d[i].abs() < 1e-7 {
                if o[i] < self.min[i] || o[i] > self.max[i] { return; }
            } else {
                let a = (self.min[i] - o[i])/d[i];
                let b = (self.max[i] - o[i])/d[i];
                lo = lo.max(a.min(b));
                hi = hi.min(a.max(b));
                if lo > hi + 1e-5 { return; }
            }
        }
        if let Some(pair) = &self.children {
            for child in pair.iter() { child.trace(tris, o, d, hits); }
            return;
        }
        for &Triangle(a,b,c) in &tris[self.start..self.end] {
            let e = b-a;
            let f = c-a;
            let cross = d.cross(f);
            let det = e.dot(cross);
            if det.abs() < 1e-7 { continue; }
            let u = (o-a).dot(cross)/det;
            let q = (o-a).cross(e);
            let v = d.dot(q)/det;
            if u < -1e-5 || v < -1e-5 || u+v > 1.00001 { continue; }
            let t = f.dot(q)/det;
            if (0.001..64.).contains(&t) {
                hits.0 = hits.0.min(t);
                hits.1 = hits.1.max(t);
            }
        }
    }
}

struct Tree(Vec<Triangle>, Node);
impl Tree {
    fn new(surface: &Surface) -> Option<Self> {
        if surface.triangles.len() > 150_000 || surface.vertices.iter().any(|&v| !valid(v)) { return None; }
        let mut tris = Vec::new();
        for &[i,j,k] in &surface.triangles {
            let v = &surface.vertices;
            let (a,b,c) = (*v.get(i)?, *v.get(j)?, *v.get(k)?);
            if (b-a).cross(c-a).length_squared() > 1e-12 { tris.push(Triangle(a,b,c)); }
        }
        if tris.is_empty() { return None; }
        let root = Node::build(&mut tris, 0);
        Some(Self(tris, root))
    }

    fn ray(&self, o: Vec3, d: Vec3) -> Option<(f32, f32)> {
        let mut hits = (f32::INFINITY, 0.);
        self.1.trace(&self.0, o, d, &mut hits);
        (hits.1 > 0.).then_some(hits)
    }
}

fn valid(p: Vec3) -> bool { p.is_finite() && p.length_squared() < 250. * 250. }

const BINS: usize = 96;
type Rim = [Option<(f32, f32)>; BINS];

fn opening(cap: &Tree, center: Vec3) -> Option<Rim> {
    let step = (cap.1.max.x - cap.1.min.x) / 96.;
    if !(0.001..1.).contains(&step) { return None; }
    let mut rim = [None; BINS];
    for (i, sample) in rim.iter_mut().enumerate() {
        let a = i as f32 * TAU / BINS as f32;
        let dir = Vec3::new(0., a.cos(), a.sin());
        let at = |x| cap.ray(Vec3::new(x, center.y, center.z), dir).map(|t| t.0);
        for j in 1..=96 {
            let mut x = cap.1.min.x + step * j as f32;
            if let Some(mut radius) = at(x) {
                let mut low = x - step;
                for _ in 0..7 {
                    let mid = (x+low)*0.5;
                    if let Some(r) = at(mid) { x = mid; radius = r; } else { low = mid; }
                }
                *sample = Some((x, radius));
                break;
            }
        }
    }
    // A headband has no roof. An open strip or an isolated visor is not a cap.
    cap.ray(center, Vec3::X)?;
    (rim.iter().flatten().count() >= BINS * 3 / 4).then_some(rim)
}

fn edge(rim: &Rim, dir: Vec3) -> Option<(f32,f32)> {
    let t = dir.z.atan2(dir.y).rem_euclid(TAU) * BINS as f32 / TAU;
    let i = t as usize % BINS;
    let f = t.fract();
    match (rim[i], rim[(i+1)%BINS]) {
        (Some((a,r)),Some((b,s))) if (a-b).abs()<3. && (r-s).abs()<3. =>
            Some((a+(b-a)*f, r+(s-r)*f)),
        (a,b) => if f < 0.5 { a } else { b },
    }
}

#[derive(Default)]
pub(crate) struct Fit {
    pub points: Vec<Vec3>,
    pub pins: Vec<f32>,
    pub moved: usize,
    pub covered: usize,
    pub peak: f32,
}

pub(crate) fn fit(head: &Surface, cap: &Surface, hair: &[Vec3]) -> Option<Fit> {
    if hair.is_empty() || hair.len()>60_000 { return None; }
    let skull = Tree::new(head)?;
    let shell = Tree::new(cap)?;
    let mut center = (skull.1.min+skull.1.max)*0.5;
    center.x += (skull.1.max.x-skull.1.min.x)*0.05;
    // Classify by the actual worn shell. A low skirt (helmets and masks)
    // reaches below the upper half of the head. A floating ornament can
    // have a roof without intersecting the crown. Keep both stock.
    if shell.1.min.x < center.x || shell.1.min.x > skull.1.max.x { return None; }
    let rim = opening(&shell, center)?;
    let mut out = Fit::default();
    for &p in hair {
        if !valid(p) { return None; }
        let origin = Vec3::new(center.x.min(p.x),center.y,center.z);
        let dist = p.distance(origin);
        let dir = (p-origin).normalize_or_zero();
        let mut push = 0.;
        let mut pin = 0.;
        if dist > 0.001 {
            if let Some((wall,_)) = shell.ray(origin, dir) {
                let mut goal = wall - 0.20;
                if let Some((_,scalp)) = skull.ray(origin,dir) {
                    if wall > scalp+0.08 && dist >= scalp { goal = goal.max((scalp+0.05).min(wall-0.08)); }
                }
                if goal < 0.05 { return None; }
                push = (dist-goal).max(0.);
                pin = 1.;
                out.covered += 1;
            } else if let Some((height,radius)) = edge(&rim,dir) {
                let radial = dir.y.hypot(dir.z);
                if radial > 0.001 {
                    let reach = radius/radial;
                    let gap = height - (origin.x+reach*dir.x);
                    if gap > 0. {
                        let scalp = skull.ray(origin,dir).map_or(0., |t| t.1);
                        let amount = (dist-(reach-0.2).max(scalp+0.05)).max(0.);
                        let width = (amount*2.3).clamp(3.6,32.);
                        let t = (1.-gap/width).clamp(0.,1.);
                        pin = t*t*t*(10.+t*(-15.+6.*t));
                        push = pin*amount;
                    }
                }
            }
        }
        if !push.is_finite() || push > 16. { return None; }
        out.moved += usize::from(push > 1e-4);
        out.peak = out.peak.max(push);
        out.points.push(p-dir*push);
        out.pins.push(pin.clamp(0.,1.));
    }
    (out.covered > 0).then_some(out)
}
