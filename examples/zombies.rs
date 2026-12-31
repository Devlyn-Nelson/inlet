//! Third-person zombie arena. Run with `cargo demo zombies`.

#[path = "zombies/game.rs"]
mod game;

use bevy::{
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    prelude::*,
    window::{CursorGrabMode, CursorOptions},
};
use game::{
    Action, AimedPickup, ArenaPlugin, ArenaStep, BLAST_RADIUS, BODY, CRITICAL_HIT_HEIGHT, FOG_END,
    FloatingIndicator, GUN_OFFSET, Horde, IndicatorKind, MAX_HEALTH, PICKUP_SIZE, Pickup, Player,
    SMACK_COOLDOWN, Scout, ScoutBlast, Shot, ZOMBIE_BODY, Zombie, arena_running, camera_pose,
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
                animate_gun.after(add_models),
                follow_player,
                recenter_floor.after(follow_player),
                update_hud,
                update_overlay,
                draw_shots,
                draw_blasts,
                draw_indicators.after(follow_player),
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
struct Gun;

#[derive(Component)]
struct PickupPrompt;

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
    pickup: Mesh3d,
    pickup_ammo: MeshMaterial3d<StandardMaterial>,
    pickup_health: MeshMaterial3d<StandardMaterial>,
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
        pickup: Mesh3d(meshes.add(Cuboid::from_size(Vec3::splat(PICKUP_SIZE)))),
        pickup_ammo: MeshMaterial3d(materials.add(Color::srgb_u8(255, 132, 32))),
        pickup_health: MeshMaterial3d(materials.add(Color::srgb_u8(54, 223, 105))),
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
        camera_pose(&Transform::default(), false, 0.0),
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
            GlobalZIndex(1),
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
            overlay.spawn((
                PickupPrompt,
                Text::default(),
                TextFont::from_font_size(16.0),
                TextLayout::justify(Justify::Center),
                Node {
                    position_type: PositionType::Absolute,
                    top: percent(50),
                    left: px(0),
                    right: px(0),
                    margin: UiRect::top(px(22)),
                    ..default()
                },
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
    pickups: Query<(Entity, &Pickup), Added<Pickup>>,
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
                parent
                    .spawn((
                        Gun,
                        Transform::from_translation(GUN_OFFSET),
                        Visibility::default(),
                    ))
                    .with_children(|gun| {
                        gun.spawn((
                            models.barrel.clone(),
                            models.black.clone(),
                            Transform::default(),
                        ));
                        gun.spawn((
                            models.grip.clone(),
                            models.black.clone(),
                            Transform::from_xyz(0.0, -0.19, 0.23),
                        ));
                    });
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
    for (entity, pickup) in &pickups {
        let material = match pickup {
            Pickup::Ammo(_) => &models.pickup_ammo,
            Pickup::Health(_) => &models.pickup_health,
        };
        commands
            .entity(entity)
            .insert((models.pickup.clone(), material.clone()));
    }
}

fn animate_gun(player: Single<&Player>, mut gun: Single<&mut Transform, With<Gun>>) {
    let elapsed = SMACK_COOLDOWN
        .saturating_sub(player.smack_remaining)
        .as_secs_f32();
    let phase = (elapsed / 0.24).min(1.0);
    let swing = if phase < 1.0 {
        (phase * std::f32::consts::PI).sin()
    } else {
        0.0
    };
    gun.translation = GUN_OFFSET + Vec3::new(-0.38, 0.08, -0.30) * swing;
    gun.rotation = Quat::from_rotation_y(1.2 * swing);
}

type ScoutPose<'w, 's> = Single<'w, 's, &'static Transform, (With<Scout>, Without<Camera3d>)>;

fn follow_player(
    player: Single<(&Transform, &Player, &InputBindings<Action>), Without<Camera3d>>,
    scout: Option<ScoutPose>,
    mut camera: Single<&mut Transform, With<Camera3d>>,
) {
    **camera = if let Some(scout) = scout {
        camera_pose(&scout, false, player.1.motion.look_pitch - 0.205)
    } else {
        camera_pose(
            player.0,
            player.2.pressed(&Action::Zoom),
            player.1.motion.look_pitch,
        )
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

fn draw_indicators(
    mut commands: Commands,
    camera: Single<(&Camera, &Transform), With<Camera3d>>,
    mut indicators: Query<(Entity, &FloatingIndicator, Option<&mut Node>)>,
) {
    let (camera, pose) = camera.into_inner();
    let view = GlobalTransform::from(*pose);
    let viewport = camera.logical_viewport_size();
    for (entity, indicator, node) in &mut indicators {
        let screen = camera
            .world_to_viewport(&view, indicator.position)
            .ok()
            .filter(|point| {
                viewport
                    .is_some_and(|size| point.cmpge(Vec2::ZERO).all() && point.cmple(size).all())
            });
        let display = if screen.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if let Some(mut node) = node {
            node.display = display;
            if let Some(point) = screen {
                node.left = px(point.x + 12.0);
                node.top = px(point.y - 14.0);
            }
        } else {
            let point = screen.unwrap_or_default();
            let (label, color, size) = match indicator.kind {
                IndicatorKind::Damage if indicator.amount > 1 => (
                    indicator.amount.to_string(),
                    Color::srgb_u8(255, 195, 76),
                    30.0,
                ),
                IndicatorKind::Damage => (indicator.amount.to_string(), Color::WHITE, 22.0),
                IndicatorKind::Ammo => (
                    format!("+{}", indicator.amount),
                    Color::srgb_u8(255, 132, 32),
                    26.0,
                ),
                IndicatorKind::Health => (
                    format!("+{}", indicator.amount),
                    Color::srgb_u8(92, 238, 131),
                    26.0,
                ),
            };
            commands.entity(entity).insert((
                Text::new(label),
                TextFont::from_font_size(size),
                TextColor(color),
                TextShadow {
                    offset: Vec2::splat(2.0),
                    ..default()
                },
                Node {
                    position_type: PositionType::Absolute,
                    display,
                    left: px(point.x + 12.0),
                    top: px(point.y - 14.0),
                    ..default()
                },
            ));
        }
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
                let smack = if player.smack_remaining.is_zero() {
                    "Smack ready".to_owned()
                } else {
                    format!("Smack {:.1}s", player.smack_remaining.as_secs_f32())
                };
                format!(
                    "Horde {}  ·  Kills {}/{}\nAmmo {}  ·  {smack}\n{speed}  ·  {dash}\n{}",
                    horde.target, player.kills, horde.next, player.ammo, replay.status(ghost.is_some()),
                )
            }
            HudText::Controls => format!(
                "WASD / Left stick   Move     ·     Mouse / Right stick   Aim     ·     {} / South   Jump (hold 1s for high jump)\n                 {} / Left stick click   Sprint     ·     {} / East   Dash     ·     Dash → Jump   Diagonal jump\n                 {} / Right Shift / RT   Shoot     ·     {} / LT   Zoom     ·     Hold Q / LB   Scout     ·     Esc / Select   Pause
                 F / West   Gun smack     ·     E / North   Collect box     ·     Top {:.0}% hit   3 damage",
                primary(Action::Jump),
                primary(Action::Sprint),
                primary(Action::Dash),
                primary(Action::Shoot),
                primary(Action::Zoom),
                (1.0 - CRITICAL_HIT_HEIGHT) * 100.0,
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
    (menu, aimed_pickup): (Res<ControlsMenu>, Res<AimedPickup>),
    contexts: Res<inlet::ActiveContexts>,
    mut overlay: Single<&mut BackgroundColor, With<Overlay>>,
    mut prompt: Single<&mut Text, (With<Prompt>, Without<PickupPrompt>)>,
    mut pickup_prompt: Single<&mut Text, With<PickupPrompt>>,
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
    let pickup = if running && player.0.health > 0 && scout.is_none() {
        match aimed_pickup.0 {
            Some(Pickup::Ammo(amount)) => format!("E / North   Pick up {amount} ammo"),
            Some(Pickup::Health(_)) if player.0.health == MAX_HEALTH => "Health full".into(),
            Some(Pickup::Health(percent)) => format!("E / North   Pick up {percent}% health"),
            None => String::new(),
        }
    } else {
        String::new()
    };
    if pickup_prompt.0 != pickup {
        pickup_prompt.0 = pickup;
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
