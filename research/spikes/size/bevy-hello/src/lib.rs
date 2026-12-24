//! Floor cost of: a general-purpose Rust game engine in the browser.
use bevy::prelude::*;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn start() {
    App::new().add_plugins(DefaultPlugins).add_systems(Startup, setup).run();
}

fn setup(mut c: Commands, mut m: ResMut<Assets<Mesh>>, mut s: ResMut<Assets<StandardMaterial>>) {
    c.spawn((Mesh3d(m.add(Cuboid::default())), MeshMaterial3d(s.add(Color::WHITE))));
    c.spawn((Camera3d::default(), Transform::from_xyz(3., 3., 3.).looking_at(Vec3::ZERO, Vec3::Y)));
    c.spawn(PointLight::default());
}
