//! Arena simulation shared by the rendered example and its headless tests.

#[path = "menu.rs"]
pub mod menu;
#[path = "replay.rs"]
pub mod replay;

use std::{
    hash::{BuildHasher, RandomState},
    time::Duration,
};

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
pub const ZOMBIE_HEALTH: u8 = 3;
const ZOMBIE_SPACING: Vec2 = Vec2::new(ZOMBIE_BODY.x * 0.5, ZOMBIE_BODY.z * 0.5);
pub const CRITICAL_HIT_HEIGHT: f32 = 0.75;
const CRITICAL_DAMAGE: u8 = 3;
const MAX_LOOK_PITCH: f32 = 1.4;
pub const MAX_HEALTH: u32 = 100;
pub const STARTING_AMMO: u32 = 9;
pub const SMACK_COOLDOWN: Duration = Duration::from_millis(1500);
const SMACK_REACH: f32 = 1.85;
pub const PICKUP_SIZE: f32 = 0.45;
pub const PICKUP_REACH: f32 = 3.0;
pub const LOOT_OUTCOMES: u64 = 2_000;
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
const CAMERA_HEIGHT: f32 = 2.1;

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
    Smack,
    Collect,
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
        .with_dual_value_binding(
            MouseLook,
            (
                AxisBinding::mouse_x_motion().with_modifier(AxisModifier::sensitivity(-0.003)),
                AxisBinding::mouse_y_motion().with_modifier(AxisModifier::sensitivity(-0.003)),
            )
                .into(),
        )
        .with_dual_value_binding(
            StickLook,
            (
                AxisBinding::gamepad_right_stick_x()
                    .with_modifier(AxisModifier::dead_zone(0.16))
                    .with_modifier(AxisModifier::sensitivity(-2.8)),
                AxisBinding::gamepad_right_stick_y()
                    .with_modifier(AxisModifier::dead_zone(0.16))
                    .with_modifier(AxisModifier::sensitivity(1.0)),
            )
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
            Smack,
            vec![KeyCode::KeyF.into(), GamepadButton::West.into()].into(),
        )
        .with_action_binding(
            Collect,
            vec![KeyCode::KeyE.into(), GamepadButton::North.into()].into(),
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
    pub next: usize,
    spawn_index: usize,
    initial_wave: bool,
}

impl Default for Horde {
    fn default() -> Self {
        Self {
            target: 1,
            next: 1,
            spawn_index: 0,
            initial_wave: true,
        }
    }
}

#[derive(Component)]
pub struct Player {
    pub health: u32,
    pub ammo: u32,
    pub smack_remaining: Duration,
    pub kills: usize,
    pub motion: Motion,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            health: MAX_HEALTH,
            ammo: STARTING_AMMO,
            smack_remaining: Duration::ZERO,
            kills: 0,
            motion: Motion::default(),
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Motion {
    pub sprinting: bool,
    pub dash_remaining: Duration,
    pub look_pitch: f32,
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

#[derive(Component)]
pub struct Zombie {
    pub health: u8,
    hit_cooldown: Duration,
}

impl Default for Zombie {
    fn default() -> Self {
        Self {
            health: ZOMBIE_HEALTH,
            hit_cooldown: Duration::ZERO,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndicatorKind {
    Damage,
    Ammo,
    Health,
}

#[derive(Component)]
pub struct FloatingIndicator {
    pub position: Vec3,
    pub amount: u32,
    pub kind: IndicatorKind,
    velocity_y: f32,
}

impl FloatingIndicator {
    fn new(position: Vec3, amount: u32, kind: IndicatorKind) -> Self {
        Self {
            position: position + Vec3::Y * 0.15,
            amount,
            kind,
            velocity_y: 3.2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Component)]
pub enum Pickup {
    Ammo(u32),
    Health(u32),
}

impl Pickup {
    pub fn from_roll(roll: u64) -> Self {
        // 1,900 ammo outcomes with 285 triple boxes, and 100 health
        // outcomes with five double heals.
        match roll {
            0..=284 => Self::Ammo(3),
            285..=1899 => Self::Ammo(1),
            1900..=1904 => Self::Health(10),
            _ => Self::Health(5),
        }
    }
}

#[derive(Default, Resource)]
struct LootRoll {
    seed: RandomState,
    next: u64,
}

impl LootRoll {
    fn pickup(&mut self) -> Pickup {
        // Drop the incomplete final interval to keep all outcomes equally likely.
        let limit = u64::MAX - u64::MAX % LOOT_OUTCOMES;
        loop {
            let roll = self.seed.hash_one(self.next);
            self.next = self.next.wrapping_add(1);
            if roll < limit {
                return Pickup::from_roll(roll % LOOT_OUTCOMES);
            }
        }
    }
}

#[derive(Default, Resource)]
pub struct AimedPickup(pub Option<Pickup>);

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
        .init_resource::<LootRoll>()
        .init_resource::<AimedPickup>()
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
                advance_indicators,
                update_scout,
                smack,
                shoot,
                resolve_kills,
                chase_player,
                maintain_horde,
                collect_pickup,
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

type ArenaCleanup<'w, 's> = Query<'w, 's, Entity, Or<(With<Zombie>, With<Pickup>)>>;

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
    cleanup: ArenaCleanup,
) {
    let (mut pose, mut player, input, index) = player.into_inner();
    let released_after = jump_release(&mut jump_events, index);

    if input.just_pressed(&Action::MoreZombies) {
        horde.next = horde.next.saturating_add(1);
        player.kills = 0;
    }
    if input.just_pressed(&Action::FewerZombies) && horde.next > 1 {
        horde.next -= 1;
        player.kills = 0;
    }
    if input.just_pressed(&Action::Restart) {
        *pose = Transform::default();
        *player = Player::default();
        *horde = Horde::default();
        for entity in &cleanup {
            commands.entity(entity).despawn();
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
    let look =
        input.get_dual_value(&Action::MouseLook) + input.get_dual_value(&Action::StickLook) * dt;
    pose.rotate_y(look.x);
    motion.look_pitch = (motion.look_pitch + look.y).clamp(-MAX_LOOK_PITCH, MAX_LOOK_PITCH);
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
    Query<'w, 's, (&'static Transform, &'static mut Zombie), Without<Scout>>;

fn update_scout(
    mut commands: Commands,
    time: Res<Time>,
    mut blasts: MessageWriter<ScoutBlast>,
    player: Single<(&Transform, &Player, &InputBindings<Action>), Without<Scout>>,
    scout: Option<Single<(Entity, &mut Transform), With<Scout>>>,
    mut zombies: ScoutTargets,
) {
    let (pose, player, input) = player.into_inner();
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
            for (zombie_pose, mut zombie) in &mut zombies {
                let position = zombie_pose.translation;
                if position.with_y(0.0).distance_squared(center) <= BLAST_RADIUS.powi(2) {
                    hit_zombie(
                        &mut commands,
                        &mut zombie,
                        ZOMBIE_HEALTH,
                        position + Vec3::Y * ZOMBIE_BODY.y * 0.65,
                    );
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

fn resolve_kills(
    mut commands: Commands,
    mut player: Single<&mut Player>,
    mut horde: ResMut<Horde>,
    mut loot: ResMut<LootRoll>,
    zombies: Query<(Entity, &Zombie, &Transform)>,
) {
    for (entity, zombie, pose) in &zombies {
        if zombie.health > 0 {
            continue;
        }
        commands.entity(entity).despawn();
        commands.spawn((
            loot.pickup(),
            Transform::from_translation(pose.translation.with_y(PICKUP_SIZE * 0.5)),
        ));

        player.kills += 1;
        if player.kills >= horde.next {
            horde.target = horde.target.saturating_add(1);
            horde.next = horde.target.ilog2() as usize;
            player.kills = 0;
        }
    }
}

pub fn camera_pose(player: &Transform, zoom: bool, look_pitch: f32) -> Transform {
    let distance = if zoom { 2.85 } else { 5.8 };
    let pitch = (look_pitch - 0.035).clamp(-MAX_LOOK_PITCH, MAX_LOOK_PITCH);
    Transform::from_translation(
        player.translation + player.rotation * Vec3::new(CAMERA_LEFT, CAMERA_HEIGHT, distance),
    )
    .with_rotation(player.rotation * Quat::from_rotation_x(pitch))
}

fn hit_zombie(commands: &mut Commands, zombie: &mut Zombie, amount: u8, position: Vec3) {
    zombie.health = zombie.health.saturating_sub(amount);
    commands.spawn(FloatingIndicator::new(
        position,
        u32::from(amount),
        IndicatorKind::Damage,
    ));
}

fn advance_indicators(
    mut commands: Commands,
    time: Res<Time>,
    player: Single<&InputBindings<Action>, With<Player>>,
    mut indicators: Query<(Entity, &mut FloatingIndicator)>,
) {
    let dt = time.delta_secs();
    let restart = player.just_pressed(&Action::Restart);
    for (entity, mut indicator) in &mut indicators {
        indicator.position.y += (indicator.velocity_y - 0.5 * GRAVITY * dt) * dt;
        indicator.velocity_y -= GRAVITY * dt;
        if restart || indicator.position.y < 0.0 {
            commands.entity(entity).despawn();
        }
    }
}

fn range_to_floor(origin: Vec3, direction: Dir3, range: f32) -> f32 {
    if direction.y < 0.0 {
        range.min(origin.y / -direction.y)
    } else {
        range
    }
}

fn smack(
    mut commands: Commands,
    time: Res<Time>,
    player: Single<(&Transform, &mut Player, &InputBindings<Action>)>,
    mut zombies: Query<(&Transform, &mut Zombie)>,
) {
    let (pose, mut player, input) = player.into_inner();
    player.smack_remaining = player.smack_remaining.saturating_sub(time.delta());
    if player.health == 0
        || input.just_pressed(&Action::Restart)
        || input.pressed(&Action::Scout)
        || !player.smack_remaining.is_zero()
        || !input.just_pressed(&Action::Smack)
    {
        return;
    }
    player.smack_remaining = SMACK_COOLDOWN;
    let forward = pose.forward();
    let nearest = zombies
        .iter_mut()
        .filter_map(|(zombie_pose, zombie)| {
            let offset = zombie_pose.translation - pose.translation;
            let horizontal = offset.with_y(0.0);
            let distance = horizontal.length();
            (zombie.health > 0
                && distance <= SMACK_REACH
                && horizontal.dot(*forward) >= distance * 0.5
                && offset.y > -ZOMBIE_BODY.y
                && offset.y < BODY.y)
                .then_some((distance, zombie_pose.translation, zombie))
        })
        .min_by(|(a, _, _), (b, _, _)| a.total_cmp(b));
    if let Some((_, position, mut zombie)) = nearest {
        hit_zombie(
            &mut commands,
            &mut zombie,
            1,
            position + Vec3::Y * ZOMBIE_BODY.y * 0.65,
        );
    }
}

fn shoot(
    mut commands: Commands,
    mut shots: MessageWriter<Shot>,
    player: Single<(&Transform, &mut Player, &InputBindings<Action>)>,
    mut zombies: Query<(Entity, &Transform, &mut Zombie)>,
) {
    let (pose, mut player, input) = player.into_inner();
    if player.health == 0
        || player.ammo == 0
        || input.just_pressed(&Action::Restart)
        || input.pressed(&Action::Scout)
        || !input.just_pressed(&Action::Shoot)
    {
        return;
    }

    player.ammo -= 1;
    let camera = camera_pose(pose, input.pressed(&Action::Zoom), player.motion.look_pitch);
    let forward = camera.forward();
    let muzzle = pose.transform_point(MUZZLE);
    let camera_range = range_to_floor(camera.translation, forward, FOG_END);
    let camera_to_muzzle = (muzzle - camera.translation)
        .dot(*forward)
        .clamp(0.0, camera_range);
    let aim_start = camera.translation + *forward * camera_to_muzzle;
    let aim_range = camera_range - camera_to_muzzle;
    let nearest = |origin: Vec3, direction: Dir3, range: f32| {
        zombies
            .iter()
            .filter(|(_, _, zombie)| zombie.health > 0)
            .filter_map(|(entity, zombie, _)| {
                let center = zombie.translation + Vec3::Y * (ZOMBIE_BODY.y * 0.5);
                let hit = ray_box_distance(origin - center, *direction, ZOMBIE_BODY * 0.5, range)?;
                Some((entity, hit))
            })
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
    };
    let aim = nearest(aim_start, forward, aim_range)
        .map_or(aim_range, |(_, distance)| (distance + 0.01).min(aim_range));
    let target = aim_start + *forward * aim;
    let direction = Dir3::new(target - muzzle).expect("the aim line is offset from the muzzle");
    let end = if let Some((entity, distance)) = nearest(muzzle, direction, muzzle.distance(target))
    {
        let point = muzzle + *direction * distance;
        if let Ok((_, zombie_pose, mut zombie)) = zombies.get_mut(entity) {
            let height = point.y - zombie_pose.translation.y;
            let damage = if height >= ZOMBIE_BODY.y * CRITICAL_HIT_HEIGHT {
                CRITICAL_DAMAGE
            } else {
                1
            };
            hit_zombie(&mut commands, &mut zombie, damage, point);
        }
        point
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

fn collect_pickup(
    mut commands: Commands,
    mut aimed: ResMut<AimedPickup>,
    player: Single<(&Transform, &mut Player, &InputBindings<Action>)>,
    pickups: Query<(Entity, &Pickup, &Transform)>,
) {
    let (pose, mut player, input) = player.into_inner();
    aimed.0 = None;
    if player.health == 0 || input.just_pressed(&Action::Restart) || input.pressed(&Action::Scout) {
        return;
    }
    let camera = camera_pose(pose, input.pressed(&Action::Zoom), player.motion.look_pitch);
    let forward = camera.forward();
    let range = range_to_floor(camera.translation, forward, FOG_END);
    let nearest = pickups
        .iter()
        .filter_map(|(entity, pickup, transform)| {
            let hit = ray_box_distance(
                camera.translation - transform.translation,
                *forward,
                Vec3::splat(PICKUP_SIZE * 0.5),
                range,
            )?;
            Some((hit, entity, *pickup, transform.translation))
        })
        .min_by(|(a, ..), (b, ..)| a.total_cmp(b));
    let Some((_, entity, pickup, position)) = nearest else {
        return;
    };
    let reach_origin = pose.translation + Vec3::Y * BODY.y * 0.5;
    if reach_origin.distance_squared(position) > PICKUP_REACH.powi(2) {
        return;
    }
    aimed.0 = Some(pickup);

    if !input.just_pressed(&Action::Collect) {
        return;
    }
    let (amount, kind) = match pickup {
        Pickup::Ammo(ammo) => {
            let before = player.ammo;
            player.ammo = player.ammo.saturating_add(ammo);
            (player.ammo - before, IndicatorKind::Ammo)
        }
        Pickup::Health(percent) => {
            let before = player.health;
            player.health = (player.health + MAX_HEALTH * percent / 100).min(MAX_HEALTH);
            (player.health - before, IndicatorKind::Health)
        }
    };
    if amount > 0 {
        commands.entity(entity).despawn();
        commands.spawn(FloatingIndicator::new(
            position + Vec3::Y * 0.65,
            amount,
            kind,
        ));
        aimed.0 = None;
    }
}

fn chase_player(
    time: Res<Time>,
    player: Single<(&Transform, &mut Player), Without<Zombie>>,
    mut zombies: Query<(&mut Transform, &mut Zombie)>,
    mut settled: Local<Vec<Vec2>>,
) {
    let (pose, mut player) = player.into_inner();
    if player.health == 0 {
        return;
    }
    settled.clear();
    for (mut zombie_pose, mut zombie) in &mut zombies {
        let offset = (pose.translation - zombie_pose.translation).with_y(0.0);
        // Leave a little overlap so the touch test is stable at walking speed.
        let gap = (offset.length() - 0.55).max(0.0);
        let destination = zombie_pose.translation
            + offset.normalize_or_zero() * gap.min(2.15 * time.delta_secs());
        let position = separate_zombie(destination.xz(), &settled);
        settled.push(position);
        zombie_pose.translation.x = position.x;
        zombie_pose.translation.z = position.y;

        zombie.hit_cooldown = zombie.hit_cooldown.saturating_sub(time.delta());
        if zombie.hit_cooldown.is_zero() && bodies_touch(pose, &zombie_pose) {
            player.health = player.health.saturating_sub(HIT_DAMAGE);
            zombie.hit_cooldown = HIT_INTERVAL;
        }
    }
}

fn separate_zombie(destination: Vec2, settled: &[Vec2]) -> Vec2 {
    let overlaps = |position: Vec2, other: Vec2| {
        position.cmpgt(other - ZOMBIE_SPACING).all() && position.cmplt(other + ZOMBIE_SPACING).all()
    };
    if !settled.iter().any(|&other| overlaps(destination, other)) {
        return destination;
    }

    // Try the nearest free position in each cardinal direction. Moving past
    // one zombie can expose another, so keep going until the lane is clear.
    let mut nearest = destination;
    let mut nearest_distance = f32::INFINITY;
    for (axis, sign) in [(0, -1.0), (0, 1.0), (1, -1.0), (1, 1.0)] {
        let mut candidate = destination;
        while let Some(&other) = settled.iter().find(|&&other| overlaps(candidate, other)) {
            candidate[axis] = other[axis] + sign * ZOMBIE_SPACING[axis];
        }
        let distance = (candidate[axis] - destination[axis]).abs();
        if distance < nearest_distance {
            nearest = candidate;
            nearest_distance = distance;
        }
    }
    nearest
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
