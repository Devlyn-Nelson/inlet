//! Arena simulation shared by the rendered example and its headless tests.

#[path = "menu.rs"]
pub mod menu;
#[path = "replay.rs"]
pub mod replay;

use std::time::Duration;

use bevy::prelude::*;
use inlet::{
    ActionCombo, ActiveContexts, ClashSettings, ClashStrategy, ComboInterruptSettings,
    ComboProgressionSettings, ComboSettings, InletEvent, InputBindings, InputContext,
    InputManagementPlugin, PlayerIndex,
    axis::{AxisAggregation, AxisBinding, AxisModifier, DualValueBinding},
    button::{
        AxisPress, BevyAxisButton, ButtonBinding, ButtonBindingKind, ButtonChord, ButtonCombo,
        ButtonEventBinding,
    },
};

pub const BODY: Vec3 = Vec3::new(0.8, 2.0, 0.65);
pub const ZOMBIE_BODY: Vec3 = Vec3::new(0.85, 1.9, 0.85);
pub const MAX_HEALTH: u32 = 100;
pub const FOG_END: f32 = 35.0;
pub const RESPAWN_DISTANCE: f32 = 46.0;
pub const BLAST_RADIUS: f32 = 4.5;
const SCOUT_SPEED: f32 = 9.5;
const SCOUT_RANGE: f32 = 22.0;
const SCOUT_HEIGHT: f32 = 1.45;
pub const GUN_OFFSET: Vec3 = Vec3::new(0.77, 1.22, -0.19);
pub const MUZZLE: Vec3 = Vec3::new(0.77, 1.22, -0.59);
pub const DASH_COOLDOWN: Duration = Duration::from_secs(3);
pub const HIGH_JUMP_HOLD: Duration = Duration::from_secs(1);
pub const COMBO_WINDOW: Duration = Duration::from_millis(350);
const WALK_SPEED: f32 = 4.5;
const GRAVITY: f32 = 18.0;
const HIT_INTERVAL: Duration = Duration::from_secs(1);
const HIT_DAMAGE: u32 = 10;
const CHEAT_WINDOW: Duration = Duration::from_millis(900);
const CAMERA_LEFT: f32 = -1.02;

#[derive(Clone, Copy)]
enum Direction {
    Up,
    Right,
    Down,
    Left,
}

use Direction::{Down, Left, Right, Up};

const MORE_ZOMBIES: [Direction; 8] = [Up, Up, Right, Down, Left, Down, Right, Up];
const FEWER_ZOMBIES: [Direction; 8] = [Down, Down, Left, Up, Right, Up, Left, Down];
const ARENA: InputContext = InputContext("arena");
const PAUSE_MENU: InputContext = InputContext("pause");

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Action {
    Move,
    Scout,
    ScoutMove,
    MouseLook,
    StickLook,
    Jump,
    Sprint,
    Dash,
    DiagonalJump,
    Shoot,
    Zoom,
    MoreZombies,
    FewerZombies,
    Restart,
    Pause,
    Record,
    Replay,
}

pub fn arena_running(contexts: Res<ActiveContexts>) -> bool {
    contexts.contains(ARENA)
}

fn directional_axes(guard: Option<&ButtonChord>) -> (Vec<AxisBinding>, Vec<AxisBinding>) {
    let with_guard = |axis: AxisBinding| match guard {
        Some(chord) => axis.while_held(chord.clone()),
        None => axis,
    };
    (
        [
            AxisBinding::keyboard_da(),
            AxisBinding::gamepad_left_stick_x(),
        ]
        .into_iter()
        .map(with_guard)
        .collect(),
        [
            AxisBinding::keyboard_ws(),
            AxisBinding::gamepad_left_stick_y(),
        ]
        .into_iter()
        .map(with_guard)
        .collect(),
    )
}

fn cheat_code(sequence: [Direction; 8]) -> Vec<ButtonBinding> {
    let buttons = |direction| -> (ButtonBindingKind, ButtonBindingKind) {
        let (key, pad) = match direction {
            Up => (KeyCode::ArrowUp, GamepadButton::DPadUp),
            Right => (KeyCode::ArrowRight, GamepadButton::DPadRight),
            Down => (KeyCode::ArrowDown, GamepadButton::DPadDown),
            Left => (KeyCode::ArrowLeft, GamepadButton::DPadLeft),
        };
        (key.into(), pad.into())
    };
    let (keyboard, gamepad) = sequence.into_iter().map(buttons).unzip();
    vec![
        ButtonCombo::new(keyboard).into(),
        ButtonCombo::new(gamepad).into(),
    ]
}

fn controls() -> InputBindings<Action> {
    use Action::*;
    let (mut scout_x, mut scout_y) =
        directional_axes(Some(&ButtonChord::new(vec![KeyCode::KeyQ.into()])));
    let (pad_x, pad_y) = directional_axes(Some(&ButtonChord::new(vec![
        GamepadButton::LeftTrigger.into(),
    ])));
    scout_x.extend(pad_x);
    scout_y.extend(pad_y);
    let movement = |axes| {
        DualValueBinding::from(axes)
            .with_aggregation(AxisAggregation::MaxAbs)
            .with_radial_dead_zone(0.15)
    };
    let mut map = InputBindings::new()
        .with_context(ARENA)
        .with_dual_value_binding(Move, movement(directional_axes(None)))
        .with_dual_value_binding(ScoutMove, movement((scout_x, scout_y)))
        .with_action_binding(
            Scout,
            vec![KeyCode::KeyQ.into(), GamepadButton::LeftTrigger.into()].into(),
        )
        .with_value_binding(
            MouseLook,
            AxisBinding::mouse_x_motion()
                .with_modifier(AxisModifier::sensitivity(-0.003))
                .into(),
        )
        .with_value_binding(
            StickLook,
            AxisBinding::gamepad_right_stick_x()
                .with_modifier(AxisModifier::dead_zone(0.16))
                .with_modifier(AxisModifier::sensitivity(-2.8))
                .into(),
        )
        .with_action_binding(
            Jump,
            (
                vec![KeyCode::Space.into(), GamepadButton::South.into()],
                ButtonEventBinding::WhenReleased,
            )
                .into(),
        )
        .with_action_binding(
            Sprint,
            vec![KeyCode::ShiftLeft.into(), GamepadButton::LeftThumb.into()].into(),
        )
        .with_action_binding(
            Dash,
            vec![KeyCode::ShiftLeft.into(), GamepadButton::East.into()].into(),
        )
        .with_action_binding(DiagonalJump, Vec::<ButtonBinding>::new().into())
        .with_action_binding(
            Shoot,
            vec![
                MouseButton::Left.into(),
                KeyCode::ShiftRight.into(),
                GamepadButton::RightTrigger2.into(),
                ButtonBinding::Single(
                    BevyAxisButton::new(GamepadAxis::RightZ, AxisPress::Threshold(0.5)).into(),
                ),
            ]
            .into(),
        )
        .with_action_binding(
            Zoom,
            vec![
                MouseButton::Right.into(),
                GamepadButton::LeftTrigger2.into(),
                ButtonBinding::Single(
                    BevyAxisButton::new(GamepadAxis::LeftZ, AxisPress::Threshold(0.5)).into(),
                ),
            ]
            .into(),
        )
        .with_action_binding(MoreZombies, cheat_code(MORE_ZOMBIES).into())
        .with_action_binding(FewerZombies, cheat_code(FEWER_ZOMBIES).into())
        .with_action_binding(
            Restart,
            vec![KeyCode::Enter.into(), GamepadButton::Start.into()].into(),
        )
        .with_action_binding(Pause, menu::pause_buttons().into())
        .with_action_binding(Record, KeyCode::F9.into())
        .with_action_binding(Replay, KeyCode::F10.into());
    map.register_action_combo(
        DiagonalJump,
        ActionCombo::new([Dash, Jump]).with_settings(
            ComboSettings::default()
                .with_tolerance(COMBO_WINDOW)
                .with_interrupt_settings(ComboInterruptSettings::NoBreak)
                .with_progression_settings(ComboProgressionSettings::None),
        ),
    )
    .expect("dash and jump are bound before registering the combo");
    map
}

#[derive(Resource)]
pub struct Horde {
    pub target: usize,
    spawn_index: usize,
    initial_wave: bool,
}

impl Default for Horde {
    fn default() -> Self {
        Self {
            target: 1,
            spawn_index: 0,
            initial_wave: true,
        }
    }
}

#[derive(Component)]
pub struct Player {
    pub health: u32,
    pub kills: usize,
    pub motion: Motion,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            health: MAX_HEALTH,
            kills: 0,
            motion: Motion::default(),
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Motion {
    pub sprinting: bool,
    pub dash_remaining: Duration,
    last_movement: Option<Vec3>,
    combo_direction: Option<Vec3>,
    vertical_speed: f32,
    diagonal_velocity: Vec3,
    airborne: bool,
    used_air_jump: bool,
    used_diagonal: bool,
    pending_jump: Option<Jump>,
}

#[derive(Clone, Copy)]
enum Jump {
    Ground,
    Air,
}

impl Motion {
    fn launch(&mut self, height: f32) {
        self.airborne = true;
        self.vertical_speed = (2.0 * GRAVITY * height).sqrt();
    }

    fn advance_jump(&mut self, position: &mut Vec3, dt: f32) {
        if !self.airborne || dt <= 0.0 {
            return;
        }
        position.x += self.diagonal_velocity.x * dt;
        position.z += self.diagonal_velocity.z * dt;
        position.y += self.vertical_speed * dt - 0.5 * GRAVITY * dt * dt;
        self.vertical_speed -= GRAVITY * dt;
        if position.y <= 0.0 {
            position.y = 0.0;
            self.airborne = false;
            self.used_air_jump = false;
            self.used_diagonal = false;
            self.diagonal_velocity = Vec3::ZERO;
            if matches!(self.pending_jump, Some(Jump::Air)) {
                self.pending_jump = None;
            }
        }
    }

    fn update_jump(
        &mut self,
        state: inlet::button::ButtonState,
        released_after: Option<Duration>,
        diagonal: bool,
    ) {
        if state.just_pressed() {
            let direction = self.combo_direction.take();
            if diagonal
                && !self.used_diagonal
                && let Some(direction) = direction
            {
                self.used_diagonal = true;
                self.pending_jump = None;
                self.diagonal_velocity = direction * WALK_SPEED;
                self.launch(BODY.y * 0.5);
            } else {
                self.pending_jump = if !self.airborne {
                    Some(Jump::Ground)
                } else if !self.used_air_jump {
                    Some(Jump::Air)
                } else {
                    None
                };
            }
        }

        let high = state.held_for(&HIGH_JUMP_HOLD)
            || released_after.is_some_and(|duration| duration >= HIGH_JUMP_HOLD);
        match self.pending_jump {
            Some(Jump::Ground) if high || released_after.is_some() => {
                self.pending_jump = None;
                self.launch(if high { BODY.y } else { BODY.y * 0.5 });
            }
            Some(Jump::Air) if released_after.is_some() => {
                self.pending_jump = None;
                self.used_air_jump = true;
                self.launch(BODY.y * 0.5);
            }
            _ => {}
        }
    }
}

#[derive(Component, Default)]
pub struct Zombie {
    contact: Duration,
}

#[derive(Component)]
pub struct Scout;

#[derive(Message)]
pub struct ScoutBlast {
    pub center: Vec3,
}

#[derive(Message)]
pub struct Shot {
    pub muzzle: Vec3,
    pub end: Vec3,
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ArenaStep;

pub struct ArenaPlugin;

impl Plugin for ArenaPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            InputManagementPlugin::<Action>::new(),
            InputManagementPlugin::<menu::PauseAction>::new(),
        ))
        .init_resource::<Horde>()
        .init_resource::<menu::ControlsMenu>()
        .init_resource::<replay::Replay>()
        .add_message::<Shot>()
        .add_message::<ScoutBlast>()
        .add_systems(Startup, spawn_player)
        .add_systems(Update, menu::update.before(ArenaStep))
        .add_systems(
            Update,
            replay::update.in_set(replay::ReplayStep).after(ArenaStep),
        )
        .add_systems(
            Update,
            (
                control_player,
                update_scout,
                shoot,
                chase_player,
                maintain_horde,
                replay::move_ghost,
            )
                .chain()
                .in_set(ArenaStep)
                .run_if(arena_running),
        );
    }
}

fn spawn_player(mut commands: Commands, mut contexts: ResMut<ActiveContexts>) {
    contexts.push(ARENA, false);
    commands.spawn((
        Player::default(),
        Transform::default(),
        controls(),
        menu::bindings(),
        replay::paused_recorder(),
        PlayerIndex(0),
        ClashSettings::from(ClashStrategy::Disabled),
        ComboSettings::default().with_tolerance(CHEAT_WINDOW),
    ));
}

fn control_player(
    mut commands: Commands,
    mut jump_events: MessageReader<InletEvent<Action>>,
    time: Res<Time>,
    mut horde: ResMut<Horde>,
    player: Single<(
        &mut Transform,
        &mut Player,
        &InputBindings<Action>,
        &PlayerIndex,
    )>,
    zombies: Query<Entity, With<Zombie>>,
) {
    let (mut pose, mut player, input, index) = player.into_inner();
    let released_after = jump_release(&mut jump_events, index);

    if input.just_pressed(&Action::MoreZombies) {
        horde.target = horde.target.saturating_add(1);
        player.kills = 0;
    }
    if input.just_pressed(&Action::FewerZombies) && horde.target > 1 {
        horde.target -= 1;
        player.kills = 0;
    }
    if input.just_pressed(&Action::Restart) {
        *pose = Transform::default();
        *player = Player::default();
        *horde = Horde::default();
        for zombie in &zombies {
            commands.entity(zombie).despawn();
        }
        return;
    }
    if player.health == 0 {
        return;
    }

    move_actor(
        &mut pose,
        &mut player.motion,
        input,
        released_after,
        time.delta(),
    );
}

fn jump_release(
    events: &mut MessageReader<InletEvent<Action>>,
    index: &PlayerIndex,
) -> Option<Duration> {
    events
        .read()
        .filter(|event| event.kind == Action::Jump && event.player == **index)
        .map(|event| event.duration)
        .last()
}

fn move_actor(
    pose: &mut Transform,
    motion: &mut Motion,
    input: &InputBindings<Action>,
    released_after: Option<Duration>,
    delta: Duration,
) {
    let dt = delta.as_secs_f32();
    motion.advance_jump(&mut pose.translation, dt);
    let yaw = input.get_value(&Action::MouseLook) + input.get_value(&Action::StickLook) * dt;
    pose.rotate_y(yaw);
    motion.dash_remaining = motion.dash_remaining.saturating_sub(delta);
    if input.pressed(&Action::Scout) {
        motion.pending_jump = None;
        motion.combo_direction = None;
        return;
    }
    let movement = world_movement(pose, input.get_dual_value(&Action::Move));
    if movement.length_squared() > 0.0 {
        motion.last_movement = Some(movement.normalize());
    }
    if input.just_pressed(&Action::Sprint) {
        motion.sprinting = !motion.sprinting;
    }
    let speed = WALK_SPEED * if motion.sprinting { 1.5 } else { 1.0 };
    pose.translation += movement * speed * dt;

    if input.just_pressed(&Action::Dash) {
        motion.combo_direction = None;
        if motion.dash_remaining.is_zero() {
            let direction = motion.last_movement.unwrap_or(*pose.forward());
            pose.translation += direction * BODY.y;
            motion.combo_direction = Some(direction);
            motion.dash_remaining = DASH_COOLDOWN;
        }
    }
    motion.update_jump(
        input.get_action_state(&Action::Jump),
        released_after,
        input.just_pressed(&Action::DiagonalJump),
    );
}

fn world_movement(pose: &Transform, input: Vec2) -> Vec3 {
    let input = input.clamp_length_max(1.0);
    pose.rotation * Vec3::new(input.x, 0.0, -input.y)
}

type ScoutTargets<'w, 's> =
    Query<'w, 's, (Entity, &'static Transform), (With<Zombie>, Without<Scout>)>;

fn update_scout(
    mut commands: Commands,
    time: Res<Time>,
    mut horde: ResMut<Horde>,
    mut blasts: MessageWriter<ScoutBlast>,
    player: Single<(&Transform, &mut Player, &InputBindings<Action>), Without<Scout>>,
    scout: Option<Single<(Entity, &mut Transform), With<Scout>>>,
    zombies: ScoutTargets,
) {
    let (pose, mut player, input) = player.into_inner();
    let valid = player.health > 0 && !input.just_pressed(&Action::Restart);
    let center = pose.translation.with_y(SCOUT_HEIGHT);
    let advance = |scout: &mut Transform| {
        let velocity = world_movement(pose, input.get_dual_value(&Action::ScoutMove)) * SCOUT_SPEED;
        let offset = scout.translation + velocity * time.delta_secs() - center;
        scout.translation = center + offset.clamp_length_max(SCOUT_RANGE);
        scout.rotation = pose.rotation;
    };
    if let Some(scout) = scout {
        let (entity, mut scout) = scout.into_inner();
        if valid && input.pressed(&Action::Scout) {
            advance(&mut scout);
            return;
        }

        commands.entity(entity).despawn();
        if valid && input.just_released(&Action::Scout) {
            let center = scout.translation.with_y(0.0);
            blasts.write(ScoutBlast { center });
            for (entity, zombie) in &zombies {
                if zombie.translation.with_y(0.0).distance_squared(center) <= BLAST_RADIUS.powi(2) {
                    commands.entity(entity).despawn();
                    credit_kill(&mut player, &mut horde);
                }
            }
        }
    } else if valid && input.just_pressed(&Action::Scout) {
        let start = center + *pose.forward() * 1.7;
        let mut scout = Transform::from_translation(start);
        advance(&mut scout);
        commands.spawn((Scout, scout));
    }
}

fn credit_kill(player: &mut Player, horde: &mut Horde) {
    player.kills += 1;
    if player.kills >= horde.target {
        horde.target = horde.target.saturating_add(1);
        player.kills = 0;
    }
}

pub fn camera_pose(player: &Transform, zoom: bool) -> Transform {
    let distance = if zoom { 2.85 } else { 5.8 };
    // Camera and player share a heading. The reticle looks just down from level.
    Transform::from_translation(
        player.translation + player.rotation * Vec3::new(CAMERA_LEFT, 1.79, distance),
    )
    .with_rotation(player.rotation * Quat::from_rotation_x(-0.035))
}

fn shoot(
    mut commands: Commands,
    mut shots: MessageWriter<Shot>,
    mut horde: ResMut<Horde>,
    player: Single<(&Transform, &mut Player, &InputBindings<Action>)>,
    zombies: Query<(Entity, &Transform), With<Zombie>>,
) {
    let (pose, mut player, input) = player.into_inner();
    if player.health == 0
        || input.just_pressed(&Action::Restart)
        || input.pressed(&Action::Scout)
        || !input.just_pressed(&Action::Shoot)
    {
        return;
    }

    let camera = camera_pose(pose, input.pressed(&Action::Zoom));
    let muzzle = pose.transform_point(MUZZLE);
    let camera_to_muzzle = (camera.translation - muzzle).dot(*camera.back());
    let aim_start = camera.translation + *camera.forward() * camera_to_muzzle;
    let aim_range = FOG_END - camera_to_muzzle;
    let nearest = |origin: Vec3, direction: Dir3, range: f32| {
        zombies
            .iter()
            .filter_map(|(entity, zombie)| {
                let center = zombie.translation + Vec3::Y * (ZOMBIE_BODY.y * 0.5);
                let hit = ray_box_distance(origin - center, *direction, ZOMBIE_BODY * 0.5, range)?;
                Some((entity, hit))
            })
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
    };
    let aim = nearest(aim_start, camera.forward(), aim_range)
        .map_or(aim_range, |(_, distance)| (distance + 0.01).min(aim_range));
    let target = aim_start + *camera.forward() * aim;
    let direction = Dir3::new(target - muzzle).expect("the aim line is offset from the muzzle");
    let end = if let Some((entity, distance)) = nearest(muzzle, direction, muzzle.distance(target))
    {
        commands.entity(entity).despawn();
        credit_kill(&mut player, &mut horde);
        muzzle + *direction * distance
    } else {
        target
    };
    shots.write(Shot { muzzle, end });
}

/// Intersect the ray with each of the box's three axis intervals.
fn ray_box_distance(origin: Vec3, direction: Vec3, half_size: Vec3, range: f32) -> Option<f32> {
    let mut enter = 0.0_f32;
    let mut exit = range;
    for axis in 0..3 {
        if direction[axis].abs() <= f32::EPSILON {
            if origin[axis].abs() > half_size[axis] {
                return None;
            }
            continue;
        }
        let a = (-half_size[axis] - origin[axis]) / direction[axis];
        let b = (half_size[axis] - origin[axis]) / direction[axis];
        enter = enter.max(a.min(b));
        exit = exit.min(a.max(b));
    }
    (enter <= exit).then_some(enter)
}

fn chase_player(
    time: Res<Time>,
    player: Single<(&Transform, &mut Player), Without<Zombie>>,
    mut zombies: Query<(&mut Transform, &mut Zombie)>,
) {
    let (pose, mut player) = player.into_inner();
    if player.health == 0 {
        return;
    }
    for (mut zombie_pose, mut zombie) in &mut zombies {
        let offset = (pose.translation - zombie_pose.translation).with_y(0.0);
        // Leave a little overlap so the touch test is stable at walking speed.
        let gap = (offset.length() - 0.55).max(0.0);
        zombie_pose.translation += offset.normalize_or_zero() * gap.min(2.15 * time.delta_secs());
        if bodies_touch(pose, &zombie_pose) {
            zombie.contact += time.delta();
            while zombie.contact >= HIT_INTERVAL {
                zombie.contact -= HIT_INTERVAL;
                player.health = player.health.saturating_sub(HIT_DAMAGE);
            }
        } else {
            zombie.contact = Duration::ZERO;
        }
    }
}

fn bodies_touch(player: &Transform, zombie: &Transform) -> bool {
    let offset = player.translation - zombie.translation;
    if offset.y >= ZOMBIE_BODY.y || offset.y <= -BODY.y {
        return false;
    }
    // The upright prisms overlap if their footprints overlap on all four edge normals.
    let right = *player.right();
    let back = *player.back();
    [Vec3::X, Vec3::Z, right, back].into_iter().all(|axis| {
        let player_radius = 0.5 * (BODY.x * axis.dot(right).abs() + BODY.z * axis.dot(back).abs());
        let zombie_radius = 0.5 * (ZOMBIE_BODY.x * axis.x.abs() + ZOMBIE_BODY.z * axis.z.abs());
        offset.dot(axis).abs() <= player_radius + zombie_radius
    })
}

fn maintain_horde(
    mut commands: Commands,
    mut horde: ResMut<Horde>,
    player: Single<&Transform, With<Player>>,
    scout: Option<Single<&Transform, With<Scout>>>,
    zombies: Query<(Entity, &Transform), With<Zombie>>,
) {
    let center = player.translation.with_y(0.0);
    let spawn_distance = RESPAWN_DISTANCE
        + scout.map_or(0.0, |scout| scout.translation.with_y(0.0).distance(center));
    let count = zombies.iter().len();
    if count > horde.target {
        let mut farthest: Vec<_> = zombies.iter().collect();
        farthest.sort_by(|(_, a), (_, b)| {
            center
                .distance_squared(b.translation)
                .total_cmp(&center.distance_squared(a.translation))
        });
        for (entity, _) in farthest.into_iter().take(count - horde.target) {
            commands.entity(entity).despawn();
        }
    }
    for index in count..horde.target {
        let position = if horde.initial_wave && index == 0 {
            Vec3::new(CAMERA_LEFT, 0.0, -11.0)
        } else {
            let angle = horde.spawn_index as f32 * 2.399_963_1;
            let (sin, cos) = angle.sin_cos();
            Vec3::new(sin, 0.0, -cos) * spawn_distance
        };
        horde.spawn_index += 1;
        commands.spawn((
            Zombie::default(),
            Transform::from_translation(center + position),
        ));
    }
    horde.initial_wave = false;
}
