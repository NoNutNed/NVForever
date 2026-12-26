//! Rigid hair in Bip01 Head coordinates (+X crown, +Y facial direction).
use bevy::prelude::*;

const STEP:f32=1./120.;
const LINKS:usize=4;
const HANG:f32=5.5;
const LIMIT:f32=2.;

#[derive(Clone,Copy)]
pub(super) struct Capsule(pub Vec3,pub Vec3,pub f32);

impl Capsule {
    fn project(&self, rest:Vec3, point:Vec3)->Vec3 {
        let axis=self.1-self.0;
        let radial=|p:Vec3| p-self.0-axis*((p-self.0).dot(axis)/axis.length_squared().max(1e-6)).clamp(0.,1.);
        let d = radial(point);
        let old = radial(rest);
        let clearance = self.2.min(old.length());
        // Strong motion can cross the axis. Project back onto the supporting
        // plane on the rest side so a subsequent travel clamp stays outside.
        if d.dot(old) <= 0. {
            let normal = old.normalize_or_zero();
            return point + normal * (clearance - old.length() - (point - rest).dot(normal)).max(0.);
        }
        if d.length_squared() >= clearance * clearance { return point; }
        point + d.normalize_or_zero() * (clearance - d.length())
    }
}

#[derive(Default,Clone,Copy)]
struct Node { offset:Vec3, velocity:Vec3 }

struct Guide {
    anchor:Vec3, link:Vec3, nodes:[Node;LINKS+1], fine:bool
}

impl Guide {
    fn step(&mut self,force:Vec3,alpha:Vec3,spin:Vec3,limit:f32){
        for i in 1..=LINKS {
            let r=self.anchor+self.link*i as f32;
            let n=&mut self.nodes[i];
            let inertia=force-alpha.cross(r)-spin.cross(spin.cross(r));
            let k=if self.fine {105.}else{140.};
            n.velocity+=(inertia.clamp_length_max(2300.)-n.offset*k-n.velocity*17.)*STEP;
            let predicted=n.offset+n.velocity*STEP;
            let prev=self.nodes[i-1].offset;
            let delta=self.link+predicted-prev;
            let next=(prev-self.link+delta.normalize_or(self.link.normalize_or_zero())*self.link.length()).clamp_length_max(limit);
            self.nodes[i]=Node{offset:next,velocity:(next-self.nodes[i].offset)/STEP};
        }
    }
}

struct Binding { index:usize, rest:Vec3, guide:usize, link:usize, fraction:f32, free:f32 }
#[derive(Clone,Copy)]
struct Sample { position:Vec3, rotation:Quat, velocity:Vec3, spin:Vec3 }

pub(super) struct Solver {
    guides:Vec<Guide>, bindings:Vec<Binding>, last:Option<Sample>, remainder:f32, lift:f32,
}

fn root(parents:&mut [usize], mut i:usize)->usize {
    while parents[i]!=i { parents[i]=parents[parents[i]]; i=parents[i]; }
    i
}

impl Solver {
    pub fn analyze(points:&[Vec3], pins:&[f32], triangles:&[[usize;3]], fine:bool)->Self {
        let mut parents:Vec<_>=(0..points.len()).collect();
        for &[a,b,c] in triangles {
            let k=root(&mut parents,a);
            for i in [b,c] {let j=root(&mut parents,i);parents[j]=k;}
        }
        let mut spans=points.iter().map(|&p|(p,p)).collect::<Vec<_>>();
        for (i,&p) in points.iter().enumerate() {
            let k=root(&mut parents,i);
            let (low,high)=&mut spans[k];
            if p.x<low.x {*low=p}
            if p.x>high.x {*high=p}
        }
        let mut guides=Vec::new();
        let mut bindings=Vec::new();
        let mut ids=vec![None;points.len()];
        let mut wisps=0;
        for (index,&rest) in points.iter().enumerate(){
            let k=parents[index];
            let (tip,top)=spans[k];
            // Short hairlines and the crown stay rigid, even in multipart styles.
            let start=(top.x-1.).min(6.);
            if top.x-tip.x<HANG || tip.x>0. || start<=tip.x || rest.x>=start || pins[index]>=0.9 {continue}
            let t=((start-rest.x)/(start-tip.x)).clamp(0.,1.);
            let guide=*ids[k].get_or_insert_with(||{
                let anchor=top.lerp(tip,(top.x-start)/(top.x-tip.x));
                let fine=fine && wisps<4 && tip.x< -8.;
                if fine {wisps+=1}
                guides.push(Guide{anchor,link:(tip-anchor)/LINKS as f32,nodes:Default::default(),fine});
                guides.len()-1
            });
            let u=t*LINKS as f32;
            let link=(u as usize).min(LINKS-1);
            bindings.push(Binding{index,rest,guide,link,fraction:u-link as f32,free:t*(2.-t)*(1.-pins[index])});
        }
        Self{guides,bindings,last:None,remainder:0.,lift:0.}
    }

    pub fn counts(&self)->(usize,usize){(self.guides.len(),self.bindings.len())}

    pub fn reset(&mut self){
        self.last=None;
        self.remainder=0.;
        self.lift=0.;
        for g in &mut self.guides {g.nodes=Default::default()}
    }

    pub fn advance(&mut self,dt:f32, head:Mat4)->bool {
        if !dt.is_finite() || dt<=0. || dt>0.18 || !head.is_finite() || !(0.001..1000.).contains(&head.determinant()){
            self.reset();return false
        }
        let (scale,q,p)=head.to_scale_rotation_translation();
        if !scale.is_finite() || scale.min_element()<0.01 || !q.is_normalized() || p.abs().max_element()>1e7 {
            self.reset();return false
        }
        let Some(last)=self.last else {
            self.last=Some(Sample{position:p,rotation:q,velocity:Vec3::ZERO,spin:Vec3::ZERO});return false
        };
        let delta=p-last.position;
        let mut turn=q*last.rotation.inverse();
        if turn.w<0. { turn=-turn; }
        if delta.length()>100. || turn.w<0.5 {self.reset();return false}
        let dt=dt.max(0.0001);
        let velocity=(delta/dt).clamp_length_max(1600.);
        let spin=(turn.to_scaled_axis()/dt).clamp_length_max(12.);
        let local=q.inverse();
        let alpha=local*((spin-last.spin)/dt).clamp_length_max(100.);
        let acceleration=((velocity-last.velocity)/dt).clamp_length_max(1800.);
        self.last=Some(Sample{position:p,rotation:q,velocity,spin});
        self.remainder=(self.remainder+dt).min(12.*STEP);
        let fall=((-velocity.y-80.)/400.).clamp(0.,1.);
        while self.remainder>=STEP {
            self.remainder-=STEP;
            self.lift+=(8.*fall-self.lift)*STEP*10.;
            let force=local*(Vec3::Y*(self.lift*140.-220.)-acceleration)/scale;
            for guide in &mut self.guides {guide.step(force,alpha,local*spin,LIMIT+self.lift)}
        }
        true
    }

    #[cfg(test)]
    pub fn pose(&self, inverse: Mat4, contacts: &[Capsule], rest: &[[f32;3]], out: &mut [[f32;3]]) -> Option<f32> {
        self.pose_scaled(100, inverse, contacts, rest, out)
    }

    pub fn pose_scaled(&self, strength: u16, inverse:Mat4,contacts:&[Capsule],rest:&[[f32;3]],out:&mut [[f32;3]])->Option<f32>{
        // Scale before collision projection. Preserve exact pins and the absolute
        // ten-unit fall limit even at maximum strength.
        let gain = strength.min(200) as f32 / 100.;
        let limit = ((LIMIT + self.lift) * gain).min(10.);
        let mut peak=0f32;
        for b in &self.bindings {
            let g=&self.guides[b.guide];
            let offset=g.nodes[b.link].offset.lerp(g.nodes[b.link+1].offset,b.fraction);
            let mut point = b.rest + offset * (b.free * gain);
            for c in contacts {point=c.project(b.rest,point)}
            let d=(point-b.rest).clamp_length_max(limit * b.free);
            peak=peak.max(d.length());
            let p=Vec3::from(rest[b.index])+inverse.transform_vector3(d);
            if !p.is_finite(){return None}
            out[b.index]=p.to_array();
        }
        Some(peak)
    }
}
