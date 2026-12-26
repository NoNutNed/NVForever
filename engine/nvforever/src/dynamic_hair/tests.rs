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
        *app.world_mut().resource_mut::<Options>() = Options { headwear: !motion, motion };
        app.update();
        let copy = id(&app, primary);
        assert_ne!(copy, source.id());
        assert_eq!(id(&app, layer), copy);
        assert_eq!(id(&app, other), source.id());
        assert_eq!(app.world().get::<Visibility>(primary), Some(&Visibility::Hidden));
        assert!(app.world().get::<NotShadowCaster>(layer).is_some());
        assert!(app.world().get::<NotShadowCaster>(primary).is_none());
        *app.world_mut().resource_mut::<Options>() = Options { headwear: true, motion: true };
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
