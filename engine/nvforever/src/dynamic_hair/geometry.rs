//! Vertex state only. No engine assets, scheduling or rendering dependencies.
type Point = [f32; 3];

pub(crate) struct Geometry {
    pub authored: Vec<Point>,
    pub fitted: Vec<Point>,
    pub pins: Vec<f32>,
    pub positions: Vec<Point>,
    pub velocities: Vec<Point>,
}

impl Geometry {
    pub fn new(points: &[Point]) -> Option<Self> {
        if points.is_empty() || points.iter().flatten().any(|x| !x.is_finite()) {
            return None;
        }
        Some(Self {
            authored: points.to_vec(),
            fitted: points.to_vec(),
            // Uncovered stock hair has no hat pins. Root weights come from the card topology.
            pins: vec![0.0; points.len()],
            positions: points.to_vec(),
            velocities: vec![[0.0; 3]; points.len()],
        })
    }

    pub fn at_rest(&self) -> bool {
        self.positions == self.fitted && self.fitted == self.authored
            && self.pins.iter().all(|&p| p == 0.0)
            && self.velocities.iter().all(|v| *v == [0.0; 3])
    }

    #[cfg(test)]
    pub fn offset_fixture(&mut self, offset: f32) {
        assert!(offset.is_finite());
        for (p, rest) in self.positions.iter_mut().zip(&self.fitted) {
            *p = *rest;
            p[2] += offset.clamp(-0.125, 0.125);
        }
    }
}
