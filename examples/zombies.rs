//! Third-person zombie arena. Run with `cargo run --features examples --example zombies`.

#[path = "zombies/game.rs"]
mod game;

use bevy::{
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    prelude::*,
    window::{CursorGrabMode, CursorOptions},
};
use game::{
    Action, ArenaPlugin, ArenaStep, BLAST_RADIUS, BODY, FOG_END, GUN_OFFSET, Horde, MAX_HEALTH,
    Player, Scout, ScoutBlast, Shot, ZOMBIE_BODY, Zombie, arena_running, camera_pose,
    menu::{ControlsMenu, primary_label},
    replay::{Ghost, Replay, ReplayStep},
};
use inlet::InputBindings;

const TILE: f32 = 8.0;

fn main() {
    let fog = Color::srgb_u8(124, 145, 152);
    App::new()
        .insert_resource(ClearColor(fog))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Inlet | Zombie Arena".into(),
                resolution: (1200, 760).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(ArenaPlugin)
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (
                add_models,
                follow_player,
                recenter_floor.after(follow_player),
                update_hud,
                update_overlay,
                draw_shots,
                draw_blasts,
            )
                .after(ReplayStep),
        )
        .add_systems(Update, grab_cursor.after(ArenaStep))
        .run();
}

#[derive(Component)]
struct Floor;

#[derive(Component)]
struct HealthFill;

#[derive(Component)]
enum HudText {
    Health,
    Status,
    Controls,
}

#[derive(Component)]
struct Tracer(Timer);

#[derive(Component)]
struct BlastVisual(Timer);

#[derive(Component)]
struct Overlay;

#[derive(Component)]
struct Prompt;

#[derive(Resource)]
struct Models {
    body: Mesh3d,
    blue: MeshMaterial3d<StandardMaterial>,
    zombie: Mesh3d,
    red: MeshMaterial3d<StandardMaterial>,
    barrel: Mesh3d,
    grip: Mesh3d,
    black: MeshMaterial3d<StandardMaterial>,
    beam: Mesh3d,
    amber: MeshMaterial3d<StandardMaterial>,
    ghost: MeshMaterial3d<StandardMaterial>,
    scout: Mesh3d,
    rotors: Mesh3d,
    teal: MeshMaterial3d<StandardMaterial>,
    blast: Mesh3d,
    blast_material: MeshMaterial3d<StandardMaterial>,
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    fog: Res<ClearColor>,
) {
    commands.insert_resource(Models {
        body: Mesh3d(meshes.add(Cuboid::from_size(BODY))),
        blue: MeshMaterial3d(materials.add(Color::srgb_u8(37, 105, 249))),
        zombie: Mesh3d(meshes.add(Cuboid::from_size(ZOMBIE_BODY))),
        red: MeshMaterial3d(materials.add(Color::srgb_u8(230, 47, 51))),
        barrel: Mesh3d(meshes.add(Cuboid::new(0.22, 0.18, 0.8))),
        grip: Mesh3d(meshes.add(Cuboid::new(0.17, 0.36, 0.21))),
        black: MeshMaterial3d(materials.add(Color::srgb_u8(16, 18, 23))),
        beam: Mesh3d(meshes.add(Cuboid::new(0.025, 0.025, 1.0))),
        amber: MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb_u8(255, 196, 85),
            unlit: true,
            ..default()
        })),
        ghost: MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgba(0.25, 0.92, 1.0, 0.45),
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            ..default()
        })),
        scout: Mesh3d(meshes.add(Cuboid::new(0.72, 0.27, 0.53))),
        rotors: Mesh3d(meshes.add(Cuboid::new(1.15, 0.06, 0.17))),
        teal: MeshMaterial3d(materials.add(Color::srgb_u8(54, 220, 157))),
        blast: Mesh3d(meshes.add(Circle::new(1.0))),
        blast_material: MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgba(1.0, 0.64, 0.18, 0.48),
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            ..default()
        })),
    });

    let tile = Mesh3d(meshes.add(Plane3d::default().mesh().size(TILE, TILE)));
    let tiles = [
        MeshMaterial3d(materials.add(Color::srgb_u8(70, 91, 91))),
        MeshMaterial3d(materials.add(Color::srgb_u8(77, 99, 98))),
    ];
    // Snap by two tiles to keep the checker pattern continuous as it follows the player.
    commands
        .spawn((Floor, Transform::default(), Visibility::default()))
        .with_children(|floor| {
            for z in -7_i32..=7 {
                for x in -7_i32..=7 {
                    floor.spawn((
                        tile.clone(),
                        tiles[(x + z).rem_euclid(2) as usize].clone(),
                        Transform::from_xyz(x as f32 * TILE, 0.0, z as f32 * TILE),
                    ));
                }
            }
        });
    commands.spawn((
        DirectionalLight {
            illuminance: 8500.0,
            ..default()
        },
        Transform::default().looking_to(Vec3::new(-0.8, -1.2, -0.45), Vec3::Y),
    ));
    commands.spawn((
        Camera3d::default(),
        Tonemapping::None,
        DebandDither::Disabled,
        DistanceFog {
            color: fog.0,
            falloff: FogFalloff::Linear {
                start: 11.0,
                end: FOG_END,
            },
            ..default()
        },
        camera_pose(&Transform::default(), false),
    ));

    let panel = BackgroundColor(Color::srgba(0.035, 0.055, 0.08, 0.92));
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: px(20),
                left: px(20),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(px(14)),
                row_gap: px(8),
                ..default()
            },
            panel,
        ))
        .with_children(|hud| {
            hud.spawn((
                HudText::Health,
                Text::new("Health 100 / 100"),
                TextFont::from_font_size(20.0),
            ));
            hud.spawn((
                Node {
                    width: px(240),
                    height: px(8),
                    ..default()
                },
                BackgroundColor(Color::srgb_u8(53, 66, 79)),
            ))
            .with_child((
                HealthFill,
                Node {
                    width: percent(100),
                    height: percent(100),
                    ..default()
                },
                BackgroundColor(Color::srgb_u8(78, 190, 255)),
            ));
            hud.spawn((
                HudText::Status,
                Text::default(),
                TextFont::from_font_size(15.0),
            ));
        });
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            bottom: px(20),
            left: px(20),
            right: px(20),
            padding: UiRect::all(px(12)),
            ..default()
        },
        panel,
        HudText::Controls,
        Text::default(),
        TextFont::from_font_size(15.0),
    ));
    commands
        .spawn((
            Overlay,
            BackgroundColor(Color::NONE),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_children(|overlay| {
            overlay.spawn((
                Prompt,
                Text::new("+"),
                TextFont::from_font_size(24.0),
                TextLayout::justify(Justify::Center),
            ));
        });
}

fn add_models(
    mut commands: Commands,
    models: Res<Models>,
    players: Query<Entity, Added<Player>>,
    zombies: Query<Entity, Added<Zombie>>,
    scouts: Query<Entity, Added<Scout>>,
    ghosts: Query<Entity, Added<Ghost>>,
) {
    for player in &players {
        commands
            .entity(player)
            .insert(Visibility::default())
            .with_children(|parent| {
                parent.spawn((
                    models.body.clone(),
                    models.blue.clone(),
                    Transform::from_xyz(0.0, BODY.y * 0.5, 0.0),
                ));
                parent.spawn((
                    models.barrel.clone(),
                    models.black.clone(),
                    Transform::from_translation(GUN_OFFSET),
                ));
                parent.spawn((
                    models.grip.clone(),
                    models.black.clone(),
                    Transform::from_translation(GUN_OFFSET + Vec3::new(0.0, -0.19, 0.23)),
                ));
            });
    }
    for zombie in &zombies {
        commands
            .entity(zombie)
            .insert(Visibility::default())
            .with_child((
                models.zombie.clone(),
                models.red.clone(),
                Transform::from_xyz(0.0, ZOMBIE_BODY.y * 0.5, 0.0),
            ));
    }
    for scout in &scouts {
        commands
            .entity(scout)
            .insert((models.scout.clone(), models.teal.clone()))
            .with_children(|scout| {
                for z in [-0.2, 0.2] {
                    scout.spawn((
                        models.rotors.clone(),
                        models.black.clone(),
                        Transform::from_xyz(0.0, 0.13, z),
                    ));
                }
            });
    }
    for ghost in &ghosts {
        commands
            .entity(ghost)
            .insert(Visibility::default())
            .with_child((
                models.body.clone(),
                models.ghost.clone(),
                Transform::from_xyz(0.0, BODY.y * 0.5, 0.0),
            ));
    }
}

type ScoutPose<'w, 's> = Single<'w, 's, &'static Transform, (With<Scout>, Without<Camera3d>)>;

fn follow_player(
    player: Single<(&Transform, &InputBindings<Action>), Without<Camera3d>>,
    scout: Option<ScoutPose>,
    mut camera: Single<&mut Transform, With<Camera3d>>,
) {
    **camera = if let Some(scout) = scout {
        let mut view = camera_pose(&scout, false);
        view.rotation = scout.rotation * Quat::from_rotation_x(-0.24);
        view
    } else {
        camera_pose(player.0, player.1.pressed(&Action::Zoom))
    };
}

fn recenter_floor(
    camera: Single<&Transform, With<Camera3d>>,
    mut floor: Single<&mut Transform, (With<Floor>, Without<Camera3d>)>,
) {
    let stride = TILE * 2.0;
    floor.translation.x = (camera.translation.x / stride).round() * stride;
    floor.translation.z = (camera.translation.z / stride).round() * stride;
}

fn draw_shots(
    mut commands: Commands,
    models: Res<Models>,
    time: Res<Time>,
    mut shots: MessageReader<Shot>,
    mut tracers: Query<(Entity, &mut Tracer)>,
) {
    for (entity, mut tracer) in &mut tracers {
        if tracer.0.tick(time.delta()).is_finished() {
            commands.entity(entity).despawn();
        }
    }
    for shot in shots.read() {
        commands.spawn((
            models.beam.clone(),
            models.amber.clone(),
            Transform::from_translation(shot.muzzle.midpoint(shot.end))
                .looking_at(shot.end, Vec3::Y)
                .with_scale(Vec3::new(1.0, 1.0, shot.muzzle.distance(shot.end))),
            Tracer(Timer::from_seconds(0.075, TimerMode::Once)),
        ));
    }
}

fn draw_blasts(
    mut commands: Commands,
    models: Res<Models>,
    time: Res<Time>,
    mut blasts: MessageReader<ScoutBlast>,
    mut visuals: Query<(Entity, &mut Transform, &mut BlastVisual)>,
) {
    for (entity, mut pose, mut effect) in &mut visuals {
        effect.0.tick(time.delta());
        if effect.0.is_finished() {
            commands.entity(entity).despawn();
        } else {
            let expansion = 1.0 - (1.0 - effect.0.fraction()).powi(3);
            pose.scale = Vec3::splat(BLAST_RADIUS * expansion.max(0.12));
        }
    }

    for blast in blasts.read() {
        commands.spawn((
            models.blast.clone(),
            models.blast_material.clone(),
            Transform::from_translation(blast.center + Vec3::Y * 0.025)
                .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2))
                .with_scale(Vec3::splat(BLAST_RADIUS * 0.12)),
            BlastVisual(Timer::from_seconds(0.36, TimerMode::Once)),
        ));
    }
}

fn update_hud(
    player: Single<(&Player, &InputBindings<Action>)>,
    horde: Res<Horde>,
    replay: Res<Replay>,
    ghost: Option<Single<Entity, With<Ghost>>>,
    mut health: Single<&mut Node, With<HealthFill>>,
    mut labels: Query<(&HudText, &mut Text)>,
) {
    let (player, input) = player.into_inner();
    let width = percent(player.health as f32 / MAX_HEALTH as f32 * 100.0);
    if health.width != width {
        health.width = width;
    }
    let primary = |action| primary_label(input, action);
    for (label, mut text) in &mut labels {
        let value = match label {
            HudText::Health => format!("Health {} / {MAX_HEALTH}", player.health),
            HudText::Status => {
                let speed = if player.motion.sprinting {
                    "Sprint"
                } else {
                    "Walk"
                };
                let dash = if player.motion.dash_remaining.is_zero() {
                    "Dash ready".to_owned()
                } else {
                    format!("Dash {:.1}s", player.motion.dash_remaining.as_secs_f32())
                };
                format!(
                    "Horde {0}  ·  Kills {1}/{0}\n{speed}  ·  {dash}\n{2}",
                    horde.target,
                    player.kills,
                    replay.status(ghost.is_some()),
                )
            }
            HudText::Controls => format!(
                "WASD / Left stick   Move     ·     Mouse / Right stick   Aim     ·     {} / South   Jump (hold 1s for high jump)\n                 {} / Left stick click   Sprint     ·     {} / East   Dash     ·     Dash → Jump   Diagonal jump\n                 {} / Right Shift / RT   Shoot     ·     {} / LT   Zoom     ·     Hold Q / LB   Scout     ·     Esc / Select   Pause",
                primary(Action::Jump),
                primary(Action::Sprint),
                primary(Action::Dash),
                primary(Action::Shoot),
                primary(Action::Zoom),
            ),
        };
        if text.0 != value {
            text.0 = value;
        }
    }
}

fn update_overlay(
    player: Single<(&Player, &InputBindings<Action>)>,
    scout: Option<Single<Entity, With<Scout>>>,
    menu: Res<ControlsMenu>,
    contexts: Res<inlet::ActiveContexts>,
    mut overlay: Single<&mut BackgroundColor, With<Overlay>>,
    mut prompt: Single<&mut Text, With<Prompt>>,
) {
    let running = arena_running(contexts);
    let value = if !running {
        menu.text(player.1)
    } else if player.0.health == 0 {
        "Game over\nEnter / Start to restart".into()
    } else if scout.is_some() {
        "Release Q / LB to detonate".into()
    } else {
        "+".into()
    };
    if prompt.0 != value {
        prompt.0 = value;
    }
    let background = if !running || player.0.health == 0 {
        Color::srgba(0.035, 0.055, 0.08, 0.86)
    } else {
        Color::NONE
    };
    if overlay.0 != background {
        overlay.0 = background;
    }
}

fn grab_cursor(
    contexts: Res<inlet::ActiveContexts>,
    mut window: Single<(&Window, &mut CursorOptions)>,
) {
    let grabbed = window.0.focused && arena_running(contexts);
    if window.1.visible == grabbed {
        window.1.visible = !grabbed;
        window.1.grab_mode = if grabbed {
            CursorGrabMode::Locked
        } else {
            CursorGrabMode::None
        };
    }
}
