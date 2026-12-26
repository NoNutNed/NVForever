//! Per-draw solver lifetime and the only write path to the moving mesh.
use super::{solver::{Capsule,Solver},static_mesh::{triangles,FittedPiece},*};
use std::time::Instant;

#[derive(Resource,Default)]
pub(crate) struct Paused(pub bool);

#[derive(Component)]
pub(crate) struct Driver {
    head:Entity,
    bones:[Option<Entity>;5],
    pack:bool,
    run:Option<Run>,
}

impl Driver {
    pub(crate) fn new(head:Entity,bones:[Option<Entity>;5],pack:bool)->Self{
        Self{head,bones,pack,run:None}
    }
}

struct Run {
    id:AssetId<Mesh>,
    local:Mat4,
    solver:Solver,
    points:Vec<[f32;3]>,
    frames:u32,
    sim_us:u128,
    write_us:u128,
    peak:f32,
    moving:bool,
}

fn contacts(bones:[Option<Entity>;5],pack:bool,inv:Mat4,world:&Query<&GlobalTransform>)->Vec<Capsule>{
    let mut out=Vec::with_capacity(6);
    out.push(Capsule(Vec3::X*4.,Vec3::X*9.,6.1));
    if !inv.is_finite(){return out}
    let [neck,chest,spine,left,right]=bones.map(|e|{
        let p=inv.transform_point3(world.get(e?).ok()?.translation());
        (p.is_finite() && p.length()<80.).then_some(p)
    });
    if let Some(n)=neck {out.push(Capsule(n,Vec3::ZERO,4.35))}
    if let Some(c)=chest {
        for arm in [left,right].into_iter().flatten() {out.push(Capsule(c,arm,5.35))}
        if let Some(s)=spine {
            out.push(Capsule(c,s,8.35));
            if pack {
                let back=left.zip(right).and_then(|(l,r)|(l-r).cross(c-s).try_normalize())
                    .map_or(Vec3::NEG_Y,|v|if v.y>0. {-v}else{v});
                out.push(Capsule(c+back*10.,s+back*10.,7.35));
            }
        }
    }
    out
}

pub(super) fn animate(
    options:Res<Options>,paused:Res<Paused>,time:Res<Time>,
    mut drivers:Query<(&mut Driver,&Transform,&Mesh3d,Option<&Piece>,Option<&FittedPiece>)>,
    world:Query<&GlobalTransform>,mut meshes:ResMut<Assets<Mesh>>,
){
    let enabled = options.motion && options.strength > 0;
    for (mut driver,transform,draw,piece,fit) in &mut drivers {
        let Some((handle,state))=fit.map(|f|(&f.handle,&f.state)).or_else(||piece?.live.as_ref().map(|p|(&p.handle,&p.geometry))) else {
            driver.run=None;continue
        };
        if draw.0!=*handle {driver.run=None;continue}
        let local=transform.to_matrix();
        if driver.run.as_ref().is_some_and(|r|r.id!=handle.id()){driver.run=None}
        let valid=local.is_finite() && local.determinant().abs()>1e-7;
        if driver.run.as_ref().is_none_or(|r|r.local!=local) && enabled && valid {
            let Some(tris)=meshes.get(handle).and_then(triangles) else {continue};
            let points:Vec<_>=state.fitted.iter().map(|p|local.transform_point3((*p).into())).collect();
            if points.iter().any(|p|!p.is_finite() || p.length()>500.) {continue}
            let solver=Solver::analyze(&points,&state.pins,&tris,std::env::var("NVF_HAIR_FINE").as_deref()!=Ok("0"));
            if tracing_enabled() {info!("hair motion analyze guides={} loose={} pack={}",solver.counts().0,solver.counts().1,driver.pack)}
            driver.run=Some(Run{id:handle.id(),local,solver,points:state.fitted.clone(),frames:0,sim_us:0,write_us:0,peak:0.,moving:false});
        }
        let Driver {head,bones,pack,run}=driver.as_mut();
        let Some(run)=run else {continue};
        if run.solver.counts().0==0 || (!enabled && !run.moving) {continue}
        let start=Instant::now();
        let pose=world.get(*head).map_or(Mat4::ZERO,|g|g.to_matrix());
        let active=valid && enabled && !paused.0 && run.solver.advance(time.delta_secs(),pose);
        let mut count=0;
        let peak=if active {
            let bodies=contacts(*bones,*pack,pose.inverse(),&world);
            count=bodies.len();
            run.solver.pose_scaled(options.strength, local.inverse(),&bodies,&state.fitted,&mut run.points)
        }else{None};
        if peak.is_none(){
            // Preserve the first sample when advance is priming a new run.
            if active || !valid || !enabled || paused.0 {run.solver.reset()}
            if !run.moving {continue}
            run.points.copy_from_slice(&state.fitted);
            if tracing_enabled(){info!("hair motion restored fitted rest enabled={}",enabled)}
        }
        run.moving=peak.is_some();
        run.sim_us+=start.elapsed().as_micros();
        let upload=Instant::now();
        let Some(mut mesh)=meshes.get_mut(handle) else {continue};
        let Ok(Some(VertexAttributeValues::Float32x3(points)))=mesh.try_attribute_mut_option(Mesh::ATTRIBUTE_POSITION) else {continue};
        if points.len()!=run.points.len(){continue}
        points.copy_from_slice(&run.points);
        mesh.final_aabb=None;
        run.write_us+=upload.elapsed().as_micros();
        run.peak=run.peak.max(peak.unwrap_or_default());
        run.frames+=1;
        if tracing_enabled() && (run.frames==1 || run.frames%60==0){
            info!("hair motion frames={} contacts={count} peak={:.4} sim_us={} mesh_write_us={} bytes={}",
                run.frames,run.peak,run.sim_us,run.write_us,run.points.len()*12);
        }
    }
}
