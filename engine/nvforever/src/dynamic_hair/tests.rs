use super::*;
use bevy::{
    camera::primitives::MeshAabb,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
};

fn triangle() -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]])
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 0., 1.]; 3])
        .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, vec![[1., 0., 0., 1.]; 3])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0., 0.], [1., 0.], [0., 1.]])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.2, 0.3, 0.4, 0.5]; 3])
        .with_inserted_indices(Indices::U16(vec![0, 1, 2]))
}

#[test]
fn bounded_fixture_returns_to_authored_vertices_and_bounds() {
    let original = triangle();
    let (mut mesh, mut state) = clone_mesh(&original).unwrap();
    assert!(state.at_rest());
    assert!(mesh.asset_usage.contains(RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD));
    assert_eq!(original.asset_usage, RenderAssetUsages::RENDER_WORLD);
    let bounds = original.get_aabb().unwrap();
    for offset in [100., -100., 0.] {
        state.offset_fixture(offset);
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, state.positions.clone());
        let current = mesh.get_aabb().unwrap();
        assert_eq!(current.center.z, offset.clamp(-0.125, 0.125));
        assert_eq!(current.half_extents, bounds.half_extents);
        assert_eq!(original.get_aabb().unwrap().center, bounds.center);
    }
    assert!(state.at_rest());
    for attr in [Mesh::ATTRIBUTE_POSITION, Mesh::ATTRIBUTE_NORMAL, Mesh::ATTRIBUTE_TANGENT,
                 Mesh::ATTRIBUTE_UV_0, Mesh::ATTRIBUTE_COLOR] {
        assert_eq!(original.attribute(attr).unwrap().get_bytes(), mesh.attribute(attr).unwrap().get_bytes());
    }
    assert!(original.indices().unwrap().iter().eq(mesh.indices().unwrap().iter()));
}

#[test]
fn malformed_sources_remain_stock() {
    let mut mesh = triangle();
    mesh.insert_indices(Indices::U16(vec![0, 1, 9]));
    assert!(clone_mesh(&mesh).is_none());
    assert!(Geometry::new(&[]).is_none());
    assert!(Geometry::new(&[[0., f32::NAN, 1.]]).is_none());
}

fn setup() -> (App, Handle<Mesh>, Entity, Entity, Entity, Entity) {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default())).init_asset::<Mesh>();
    install(&mut app);
    let world = app.world_mut();
    let handle = world.resource_mut::<Assets<Mesh>>().add(triangle());
    let root = world.spawn(Transform::IDENTITY).id();
    let other = world.spawn(Mesh3d(handle.clone())).id();
    let layer = world.spawn((Mesh3d(handle.clone()), NotShadowCaster, ChildOf(root))).id();
    let primary = world.spawn((Mesh3d(handle.clone()), Visibility::Hidden, ChildOf(root),
        Piece::new(root, Some(layer), handle.clone(), None))).id();
    (app, handle, root, primary, layer, other)
}

fn id(app: &App, entity: Entity) -> AssetId<Mesh> {
    app.world().get::<Mesh3d>(entity).unwrap().0.id()
}

#[test]
fn repeated_toggles_preserve_layers_visibility_shadows_and_other_actors() {
    let (mut app, source, _, primary, layer, other) = setup();
    app.update();
    assert!(app.world().get::<Piece>(primary).unwrap().live.is_none());
    assert_eq!(app.world().resource::<Assets<Mesh>>().len(), 1);
    for motion in [false, true, false, true] {
        *app.world_mut().resource_mut::<Options>() = Options { headwear: !motion, motion, ..default() };
        app.update();
        let copy = id(&app, primary);
        assert_ne!(copy, source.id());
        assert_eq!(id(&app, layer), copy);
        assert_eq!(id(&app, other), source.id());
        assert_eq!(app.world().get::<Visibility>(primary), Some(&Visibility::Hidden));
        assert!(app.world().get::<NotShadowCaster>(layer).is_some());
        assert!(app.world().get::<NotShadowCaster>(primary).is_none());
        *app.world_mut().resource_mut::<Options>() = Options { headwear: true, motion: true, ..default() };
        app.update();
        assert_eq!(id(&app, primary), copy);
        *app.world_mut().resource_mut::<Options>() = Options::default();
        app.update();
        assert_eq!(id(&app, primary), source.id());
        assert_eq!(id(&app, layer), source.id());
        app.update();
        app.update();
        assert!(!app.world().resource::<Assets<Mesh>>().contains(copy));
    }
}

#[test]
fn rebuild_on_scale_and_morph_then_release_on_unload() {
    let (mut app, source, root, primary, _, other) = setup();
    app.world_mut().resource_mut::<Options>().motion = true;
    app.update();
    let first = id(&app, primary);
    app.world_mut().get_mut::<Transform>(root).unwrap().translation.x = 50.;
    app.update();
    assert_eq!(first, id(&app, primary));
    app.world_mut().get_mut::<Transform>(root).unwrap().scale = Vec3::splat(1.2);
    app.update();
    let scaled = id(&app, primary);
    assert_ne!(first, scaled);
    app.world_mut().resource_mut::<Assets<Mesh>>().get_mut(&source).unwrap()
        .insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0., 0., 1.], [1., 0., 1.], [0., 1., 1.]]);
    app.update();
    app.update();
    let morphed = id(&app, primary);
    assert_ne!(scaled, morphed);
    assert_eq!(app.world().get::<Piece>(primary).unwrap().live.as_ref().unwrap().geometry.authored[0][2], 1.);
    app.world_mut().despawn(root);
    app.update();
    app.update();
    assert_eq!(id(&app, other), source.id());
    assert!(!app.world().resource::<Assets<Mesh>>().contains(morphed));
}

#[test]
fn third_party_replacement_is_never_overwritten() {
    let (mut app, source, _, primary, layer, _) = setup();
    app.world_mut().resource_mut::<Options>().headwear = true;
    app.update();
    let replacement = app.world_mut().resource_mut::<Assets<Mesh>>().add(triangle());
    app.world_mut().get_mut::<Mesh3d>(primary).unwrap().0 = replacement.clone();
    app.update();
    assert_eq!(id(&app, primary), replacement.id());
    assert_eq!(id(&app, layer), source.id());
    assert!(app.world().get::<Piece>(primary).unwrap().live.is_none());
}

#[test]
fn extracted_sources_use_retained_geometry_only_when_available() {
    let (mut app, source, root, primary, _, other) = setup();
    let mut extracted = triangle();
    let cpu = extracted.take_gpu_data().unwrap();
    assert!(clone_mesh(&extracted).is_none());
    let handle = app.world_mut().resource_mut::<Assets<Mesh>>().add(extracted);
    let rigid = app.world_mut().spawn((Mesh3d(handle.clone()), ChildOf(root),
        Piece::new(root, None, handle.clone(), Some(Arc::new(cpu))))).id();
    let overridden = app.world_mut().spawn((Mesh3d(handle.clone()), ChildOf(root),
        Piece::new(root, None, handle.clone(), None))).id();
    app.world_mut().resource_mut::<Options>().motion = true;
    app.update();
    assert_ne!(id(&app, rigid), handle.id());
    assert_eq!(id(&app, overridden), handle.id());
    assert_ne!(id(&app, primary), source.id());
    assert_eq!(id(&app, other), source.id());
}

#[test]
fn stale_root_cannot_attach_to_a_recycled_entity() {
    let (mut app, source, root, _, _, _) = setup();
    app.world_mut().despawn(root);
    let stale = app.world_mut().spawn((Mesh3d(source.clone()),
        Piece::new(root, None, source.clone(), None))).id();
    let current = app.world_mut().spawn(Transform::IDENTITY).id();
    let fresh = app.world_mut().spawn((Mesh3d(source.clone()),
        Piece::new(current, None, source.clone(), None))).id();
    app.world_mut().resource_mut::<Options>().motion = true;
    app.update();
    assert_eq!(id(&app, stale), source.id());
    assert_ne!(id(&app, fresh), source.id());
}

// A closed crown with a circular opening. The player head's up axis is local X.
fn cylinder(bottom: f32, top: f32, r: f32, roof: bool) -> fit::Surface {
    let mut shape = fit::Surface::default();
    for i in 0..32 {
        let angle = std::f32::consts::TAU * i as f32 / 32.;
        for x in [bottom, top] {
            shape.vertices.push(Vec3::new(x, r*angle.cos(), r*angle.sin()));
        }
        let a = 2*i;
        let b = (a+2)%64;
        shape.triangles.extend([[a,b,b+1],[a,b+1,a+1]]);
        if roof { shape.triangles.push([a+1,b+1,64]); }
    }
    shape.vertices.push(Vec3::X*top);
    shape
}

fn cap_input() -> static_mesh::Input {
    static_mesh::Input {
        scalp: cylinder(-5.,5.,4.,true),
        cap: cylinder(2.,7.,6.,true),
        hair: vec![Vec3::X*9.,Vec3::new(1.,9.,0.),Vec3::new(-12.,9.,0.),Vec3::X*5.5],
        parts: vec![(Mat4::IDENTITY,4)],
        scale: 1.,
    }
}

#[test]
fn fit_tucks_crown_tapers_at_rim_and_preserves_exposed_lengths() {
    let src = cap_input();
    let out = fit::fit(&src.scalp,&src.cap,&src.hair).unwrap();
    assert!((out.points[0].x-6.8).abs()<0.001);
    assert_eq!(out.pins[0],1.);
    assert!(out.pins[1]>0. && out.pins[1]<1.);
    assert!(out.points[1].y<9. && out.points[1].y>4.);
    assert_eq!(out.pins[2],0.);
    assert_eq!(out.points[2],src.hair[2]);
    assert_eq!(out.pins[3],1.);
    assert_eq!(out.points[3],src.hair[3]);
    assert_eq!(out.covered,2);
    assert_eq!(out.moved,2);
    assert!(out.peak<4.);
}

#[test]
fn invalid_inputs_and_uncovered_gear_fall_back() {
    let mut src = cap_input();
    let bad = |cap: &fit::Surface| fit::fit(&src.scalp,cap,&src.hair).is_none();
    assert!(bad(&fit::Surface::default()));
    assert!(bad(&cylinder(1.,2.,6.,false)));
    let mut visor = cylinder(2.,7.,6.,true);
    visor.triangles.truncate(12);
    assert!(bad(&visor));
    let mut invalid = cylinder(2.,7.,6.,true);
    invalid.triangles.push([0,1,usize::MAX]);
    assert!(bad(&invalid));
    invalid.triangles = vec![[0,0,0]];
    assert!(bad(&invalid));
    for hair in [&[][..], &[Vec3::X*40.], &[Vec3::splat(f32::NAN)], &[-Vec3::X*10.]] {
        assert!(fit::fit(&src.scalp,&src.cap,hair).is_none());
    }
    src.scalp.vertices[0].y = f32::INFINITY;
    assert!(fit::fit(&src.scalp,&src.cap,&src.hair).is_none());
}

#[test]
fn cache_requires_identical_surfaces_transforms_and_parts() {
    let mut cache = static_mesh::Cache::default();
    assert!(!cache.switch(true));
    cache.has_hat = true;
    assert!(!cache.resolve(cap_input()).unwrap().1);
    for _ in 0..6 { assert!(cache.resolve(cap_input()).unwrap().1); }
    for n in 0..6 {
        let mut src = cap_input();
        match n {
            0 => src.scale = 0.98,
            1 => src.parts[0].0 = Mat4::from_translation(Vec3::Z),
            2 => src.hair[0].x += 0.2,
            3 => src.scalp.vertices[0].x += 0.01,
            4 => src.cap.vertices[0].x += 0.01,
            _ => src.parts = vec![(Mat4::IDENTITY,2);2],
        }
        assert!(!cache.resolve(src).unwrap().1);
        assert!(!cache.resolve(cap_input()).unwrap().1);
    }
    assert!(cache.switch(false));
    assert!(cache.switch(true));
    assert!(!cache.resolve(cap_input()).unwrap().1);
}

#[test]
fn bake_keeps_private_rest_shading_and_separate_pin_ranges() {
    let src = triangle();
    let t = Mat4::from_translation(Vec3::new(3.,2.,1.));
    let head = [Vec3::new(3.,2.,2.),Vec3::new(4.,2.,1.),Vec3::new(3.,3.,1.)];
    let (mesh,state) = static_mesh::bake(&src,t.inverse(),&head,&[1.,0.5,0.]).unwrap();
    assert_eq!(state.authored[0],[0.,0.,0.]);
    assert_eq!(state.positions,state.fitted);
    assert_eq!(state.fitted[0],[0.,0.,1.]);
    assert_eq!(state.fitted[2],state.authored[2]);
    let piece = static_mesh::FittedPiece { handle: Handle::default(), original: Handle::default(), state };
    assert_eq!(piece.state.pins,[1.,0.5,0.]);
    assert_eq!(piece.original, Handle::default());
    assert_eq!(mesh.get_aabb().unwrap().center.z,0.5);
    assert_eq!(src.get_aabb().unwrap().center.z,0.);
    assert_ne!(mesh.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap().get_bytes(),
               src.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap().get_bytes());
    assert!(static_mesh::bake(&src,t,&head,&[1.;2]).is_none());
    assert!(static_mesh::bake(&src,t,&head,&[f32::NAN;3]).is_none());
    assert!(static_mesh::bake(&src,Mat4::NAN,&head,&[1.;3]).is_none());
}

#[test]
fn scalp_blends_bind_joints_and_rejects_missing_weights() {
    let mut mesh = triangle();
    assert!(static_mesh::scalp(&mesh,&[]).is_none());
    mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_INDEX,VertexAttributeValues::Uint16x4(vec![[0,1,0,0];3]));
    mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT,vec![[0.25,0.75,0.,0.];3]);
    let palette = [Mat4::IDENTITY,Mat4::from_translation(Vec3::X*4.)];
    assert!(static_mesh::scalp(&mesh,&palette[..1]).is_none());
    let surface = static_mesh::scalp(&mesh,&palette).unwrap();
    assert_eq!(surface.vertices[0],Vec3::X*3.);
    assert_eq!(surface.triangles,vec![[0,1,2]]);
}

const STRIP: [[f32; 3]; 5] = [
    [12., -3., 0.], [3., -4., -1.], [3., -4., 1.], [-12., -7., 0.], [-12., -7., 1.],
];
const CARDS: [[usize; 3]; 3] = [[0, 1, 2], [1, 2, 3], [2, 3, 4]];
const COVER: [f32; 5] = [0., 1., 0.9, 0., 0.5];

fn strip() -> solver::Solver {
    solver::Solver::analyze(&STRIP.map(Vec3::from), &COVER, &CARDS, true)
}

#[test]
fn short_cards_and_detached_hairlines_remain_rigid() {
    let mut points = STRIP.map(Vec3::from).to_vec();
    points.extend([Vec3::X, Vec3::X * 4., Vec3::X * 3.]);
    let mut cards = CARDS.to_vec();
    cards.push([5, 6, 7]);
    let s = solver::Solver::analyze(&points, &[0.; 8], &cards, false);
    assert_eq!(s.counts(), (1, 4));
    assert_eq!(strip().counts(), (1, 2));
    assert_eq!(solver::Solver::analyze(&points, &[1.; 8], &cards, true).counts(), (0, 0));
}

#[test]
fn turning_jump_fall_and_landing_are_bounded_then_settle() {
    for hz in [8, 15, 30, 60, 144] {
        let mut s = strip();
        let mut points = STRIP;
        let mut moved = false;
        let dt = 1. / hz as f32;
        for frame in 0..hz*8 {
            let t = (frame as f32 * dt).min(2.);
            let pose = Mat4::from_rotation_translation(Quat::from_rotation_y(4.*t),
                Vec3::new(t*200., 300.*t*(2.-t), 0.));
            s.advance(dt, pose);
            let peak = s.pose(Mat4::IDENTITY, &[], &STRIP, &mut points).unwrap();
            assert!(peak <= 10.001);
            moved |= peak > 0.1;
            assert_eq!(points[..3], STRIP[..3]);
            assert!(Vec3::from(points[4]).distance(STRIP[4].into()) <= 5.001);
        }
        assert!(moved);
        let settled = points;
        let pose = Mat4::from_rotation_translation(Quat::from_rotation_y(8.), Vec3::X*400.);
        for _ in 0..hz { s.advance(dt, pose); }
        assert!(s.pose(Mat4::IDENTITY, &[], &STRIP, &mut points).unwrap() <= 2.001);
        assert!(Vec3::from(points[3]).distance(settled[3].into()) < 0.001);
    }
}

#[test]
fn invalid_input_pause_teleport_and_camera_snap_clear_history() {
    for (dt, pose) in [
        (0.5, Mat4::IDENTITY), (f32::NAN, Mat4::IDENTITY),
        (0.02, Mat4::ZERO), (0.02, Mat4::from_translation(Vec3::NAN)),
        (0.02, Mat4::from_translation(Vec3::X*500.)),
        (0.02, Mat4::from_rotation_y(3.)),
    ] {
        let mut s = strip();
        s.advance(0.02, Mat4::IDENTITY);
        s.advance(0.02, Mat4::IDENTITY);
        let mut out = STRIP;
        assert!(s.pose(Mat4::IDENTITY, &[], &STRIP, &mut out).unwrap() > 0.);
        assert!(!s.advance(dt, pose));
        assert_eq!(s.pose(Mat4::IDENTITY, &[], &STRIP, &mut out), Some(0.));
        assert_eq!(out, STRIP);
        assert!(!s.advance(0.02, Mat4::IDENTITY));
    }
}

#[test]
fn contact_preserves_clearance_and_respects_covered_roots() {
    let mut s = strip();
    for _ in 0..60 { s.advance(0.016, Mat4::IDENTITY); }
    let mut out = STRIP;
    let center = Vec3::from(STRIP[3]) - Vec3::Y*3.;
    let capsule = solver::Capsule(center-Vec3::Z, center+Vec3::Z, 3.);
    s.pose(Mat4::IDENTITY, &[], &STRIP, &mut out).unwrap();
    assert!(out[3][1] < STRIP[3][1]);
    s.pose(Mat4::IDENTITY, &[capsule], &STRIP, &mut out).unwrap();
    assert!(Vec3::from(out[3]).distance(center) >= 2.999);
    assert_eq!(out[..3], STRIP[..3]);
}

#[test]
fn switching_motion_off_restores_the_exact_fitted_mesh() {
    let (mut app, original, head, _, _, _) = setup();
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(16)));
    app.world_mut().entity_mut(head).insert(GlobalTransform::IDENTITY);
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, STRIP.to_vec())
        .with_inserted_indices(Indices::U32(CARDS.into_iter().flatten().map(|i| i as u32).collect()));
    let handle = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
    let mut state = Geometry::new(&STRIP).unwrap();
    state.authored[0][0] += 2.;
    state.pins.copy_from_slice(&COVER);
    app.world_mut().spawn((Mesh3d(handle.clone()), Transform::IDENTITY, Driver::new(head, [None;5], false),
        static_mesh::FittedPiece { original, handle: handle.clone(), state }));
    let read = |app: &App| static_mesh::positions(app.world().resource::<Assets<Mesh>>().get(&handle).unwrap()).unwrap().to_vec();
    *app.world_mut().resource_mut::<Options>() = Options { motion: true, headwear: true, ..default() };
    for _ in 0..10 { app.update(); }
    assert_ne!(read(&app)[3], STRIP[3]);
    assert_eq!(read(&app)[..3], STRIP[..3]);
    app.world_mut().resource_mut::<Options>().motion = false;
    app.update();
    assert_eq!(read(&app), STRIP);
}

#[test]
fn backpack_contact_is_separate_from_torso_and_follows_equipment() {
    fn tip(pack: bool) -> Vec3 {
        let (mut app, original, head, _, _, _) = setup();
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(16)));
        let world = app.world_mut();
        world.entity_mut(head).insert(GlobalTransform::IDENTITY);
        let chest = world.spawn(GlobalTransform::from_translation(Vec3::new(-7., -4.4, 0.))).id();
        let spine = world.spawn(GlobalTransform::from_translation(Vec3::new(-16., -4.4, 0.))).id();
        let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, STRIP.to_vec())
            .with_inserted_indices(Indices::U32(CARDS.into_iter().flatten().map(|i| i as u32).collect()));
        let handle = world.resource_mut::<Assets<Mesh>>().add(mesh);
        let state = Geometry::new(&STRIP).unwrap();
        let bones = [None, Some(chest), Some(spine), None, None];
        world.spawn((Mesh3d(handle.clone()), Transform::IDENTITY, Driver::new(head, bones, pack),
            static_mesh::FittedPiece { original, handle: handle.clone(), state }));
        *world.resource_mut::<Options>() = Options { motion: true, headwear: true, ..default() };
        for _ in 0..50 { app.update(); }
        let mesh = app.world().resource::<Assets<Mesh>>().get(&handle).unwrap();
        Vec3::from(static_mesh::positions(mesh).unwrap()[3])
    }
    let bare = tip(false);
    let packed = tip(true);
    assert!(bare.y < packed.y - 0.1);
    assert!(packed.y >= -7.051);
}

#[test]
fn sustained_fall_allows_more_lift_than_a_normal_step() {
    let mut s = strip();
    let mut points = STRIP;
    let mut peak = 0f32;
    for i in 0..120 {
        let pose = Mat4::from_translation(Vec3::NEG_Y * (i as f32 * 8.));
        s.advance(1./60., pose);
        peak = peak.max(s.pose(Mat4::IDENTITY, &[], &STRIP, &mut points).unwrap());
    }
    assert!(peak > 2. && peak <= 10.001);
    assert!(points[3][1] > STRIP[3][1]);
    assert_eq!(points[..3], STRIP[..3]);
}

#[test]
fn headwear_is_classified_by_coverage_and_height() {
    let src = cap_input();
    let check = |gear: &fit::Surface| fit::fit(&src.scalp, gear, &src.hair);
    // A shallow asymmetric crown and a broad, flared brim are both valid.
    let mut sloped = cylinder(2., 7., 6., true);
    for v in &mut sloped.vertices {
        v.x += v.z * 0.18;
    }
    assert_eq!(check(&sloped).unwrap().pins[0], 1.);
    let mut brimmed = cylinder(2., 7., 6., true);
    brimmed.append(cylinder(2., 2.2, 10., false));
    assert_eq!(check(&brimmed).unwrap().pins[0], 1.);
    assert!(check(&cylinder(-2., 7., 6., true)).is_none());
    assert!(check(&cylinder(6., 8., 6., true)).is_none());
    assert!(check(&cylinder(2., 7., 6., false)).is_none());
}

#[test]
fn single_bone_skin_and_rigid_crown_fit_identically() {
    let src = cap_input();
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    let n = src.cap.vertices.len();
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION,
        src.cap.vertices.iter().map(|p| (*p - Vec3::X * 6.).to_array()).collect::<Vec<_>>());
    mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_INDEX,
        VertexAttributeValues::Uint16x4(vec![[0; 4]; n]));
    mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, vec![[1., 0., 0., 0.]; n]);
    mesh.insert_indices(Indices::U32(src.cap.triangles.iter().flatten().map(|&i| i as u32).collect()));
    let bound = static_mesh::scalp(&mesh, &[Mat4::from_translation(Vec3::X * 6.)]).unwrap();
    let rigid = fit::fit(&src.scalp, &src.cap, &src.hair).unwrap();
    let fitted = fit::fit(&src.scalp, &bound, &src.hair).unwrap();
    assert_eq!(fitted.points, rigid.points);
    assert_eq!(fitted.pins, rigid.pins);
}

#[test]
fn strength_scales_only_free_lengths_before_collision() {
    assert_eq!(Options::default().strength, 100);
    let mut s = strip();
    for _ in 0..60 { s.advance(0.016, Mat4::IDENTITY); }
    let sample = |strength, contacts: &[solver::Capsule]| {
        let mut out = STRIP;
        let peak = s.pose_scaled(strength, Mat4::IDENTITY, contacts, &STRIP, &mut out).unwrap();
        assert_eq!(out[..3], STRIP[..3]);
        (peak, out)
    };
    assert_eq!(sample(0, &[]), (0., STRIP));
    let normal = sample(100, &[]).0;
    let strong = sample(200, &[]);
    assert!(normal > 0.1 && (strong.0 - 2. * normal).abs() < 0.001);
    assert_eq!(sample(u16::MAX, &[]), strong);
    let center = Vec3::from(STRIP[3]) - Vec3::Y * 3.;
    let capsule = solver::Capsule(center - Vec3::Z, center + Vec3::Z, 3.);
    let protected = sample(200, &[capsule]).1;
    assert!(Vec3::from(protected[3]).distance(center) >= 2.999);
    for i in 0..120 {
        s.advance(1./60., Mat4::from_translation(Vec3::NEG_Y * (i as f32 * 8.)));
    }
    let mut out = STRIP;
    assert!(s.pose_scaled(200, Mat4::IDENTITY, &[], &STRIP, &mut out).unwrap() <= 10.001);
    assert_eq!(out[..3], STRIP[..3]);
}
