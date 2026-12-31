#[path = "../examples/zombies/game.rs"]
mod game;

use std::time::Duration;

use bevy::{
    input::{InputPlugin, mouse::MouseMotion},
    prelude::*,
    time::TimeUpdateStrategy,
};
use game::{
    Action, AimedPickup, ArenaPlugin, BODY, COMBO_WINDOW, CRITICAL_HIT_HEIGHT, DASH_COOLDOWN,
    FOG_END, FloatingIndicator, GUN_OFFSET, Horde, IndicatorKind, LOOT_OUTCOMES, MAX_HEALTH,
    PICKUP_SIZE, Pickup, Player, SMACK_COOLDOWN, STARTING_AMMO, Shot, ZOMBIE_BODY, ZOMBIE_HEALTH,
    Zombie, camera_pose,
};
use inlet::{InputBindings, VirtualInput};

struct Arena {
    app: App,
    player: Entity,
}

impl Arena {
    fn new(zombies: usize) -> Self {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin, ArenaPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                10,
            )));
        app.world_mut().resource_mut::<Horde>().target = zombies;
        app.update();
        let world = app.world_mut();
        let player = world
            .query_filtered::<Entity, With<Player>>()
            .single(world)
            .unwrap();
        world.entity_mut(player).insert(VirtualInput::default());
        Self { app, player }
    }

    fn step(&mut self, steps: usize) {
        for _ in 0..steps {
            self.app.update();
        }
    }

    fn keyboard(&mut self, button: KeyCode, down: bool) {
        let mut keys = self.app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        if down {
            keys.press(button);
        } else {
            keys.release(button);
        }
    }

    fn mouse(&mut self, button: MouseButton, down: bool) {
        let mut buttons = self
            .app
            .world_mut()
            .resource_mut::<ButtonInput<MouseButton>>();
        if down {
            buttons.press(button);
        } else {
            buttons.release(button);
        }
    }

    fn pad(&mut self, button: GamepadButton, down: bool) {
        let mut pad = self
            .app
            .world_mut()
            .get_mut::<VirtualInput>(self.player)
            .unwrap();
        if down {
            pad.press(button);
        } else {
            pad.release(button);
        }
    }

    fn axis(&mut self, axis: GamepadAxis, value: f32) {
        self.app
            .world_mut()
            .get_mut::<VirtualInput>(self.player)
            .unwrap()
            .set_axis(axis, value);
    }

    fn player(&self) -> &Player {
        self.app.world().get(self.player).unwrap()
    }

    fn pose(&self) -> Transform {
        *self.app.world().get(self.player).unwrap()
    }

    fn camera(&self, zoom: bool) -> Transform {
        camera_pose(&self.pose(), zoom, self.player().motion.look_pitch)
    }

    fn mouse_motion(&mut self, delta: Vec2) {
        self.app.world_mut().write_message(MouseMotion { delta });
    }

    fn aim_at_height(&mut self, position: Vec3) {
        let camera = self.camera(false);
        let desired = (position.y - camera.translation.y).atan2(camera.translation.z - position.z);
        let current = camera.forward().y.asin();
        self.mouse_motion(Vec2::new(0.0, (current - desired) / 0.003));
        self.step(1);
    }

    fn inputs(&self) -> &InputBindings<Action> {
        self.app.world().get(self.player).unwrap()
    }

    fn add_zombie(&mut self, position: Vec3) -> Entity {
        self.app
            .world_mut()
            .spawn((Zombie::default(), Transform::from_translation(position)))
            .id()
    }

    fn set_horde(&mut self, target: usize) {
        let mut horde = self.app.world_mut().resource_mut::<Horde>();
        horde.target = target;
        horde.next = target.max(1);
    }

    fn add_pickup(&mut self, pickup: Pickup, position: Vec3) -> Entity {
        self.app
            .world_mut()
            .spawn((pickup, Transform::from_translation(position)))
            .id()
    }

    fn pickups(&mut self) -> Vec<Pickup> {
        let world = self.app.world_mut();
        world.query::<&Pickup>().iter(world).copied().collect()
    }

    fn has_entity(&self, entity: Entity) -> bool {
        self.app.world().get_entity(entity).is_ok()
    }

    fn zombie_health(&self, entity: Entity) -> u8 {
        self.app.world().get::<Zombie>(entity).unwrap().health
    }

    fn zombies(&mut self) -> Vec<(Entity, Vec3)> {
        let world = self.app.world_mut();
        world
            .query_filtered::<(Entity, &Transform), With<Zombie>>()
            .iter(world)
            .map(|(entity, pose)| (entity, pose.translation))
            .collect()
    }

    fn shots(&mut self) -> Vec<Shot> {
        self.app
            .world_mut()
            .resource_mut::<Messages<Shot>>()
            .drain()
            .collect()
    }
}

fn near(actual: f32, expected: f32, tolerance: f32) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn movement_sprint_and_dash_use_the_bound_controls_and_last_direction() {
    let mut arena = Arena::new(0);
    arena.keyboard(KeyCode::KeyD, true);
    arena.step(10);
    let walked = arena.pose().translation.x;
    assert!(walked > 0.0);

    arena.keyboard(KeyCode::ShiftLeft, true);
    arena.step(1);
    assert!(arena.player().motion.sprinting);
    near(
        arena.pose().translation.x - walked,
        BODY.y + walked * 0.15,
        0.0001,
    );
    assert_eq!(arena.player().motion.dash_remaining, DASH_COOLDOWN);
    let after_dash = arena.pose().translation.x;
    arena.step(10);
    near(
        arena.pose().translation.x - after_dash,
        walked * 1.5,
        0.0001,
    );

    arena.keyboard(KeyCode::KeyD, false);
    arena.keyboard(KeyCode::ShiftLeft, false);
    arena.step(1);
    let stopped = arena.pose().translation;
    arena.pad(GamepadButton::East, true);
    arena.step(1);
    assert_eq!(arena.pose().translation, stopped);
    assert!(arena.player().motion.sprinting);

    arena.pad(GamepadButton::East, false);
    arena.pad(GamepadButton::LeftThumb, true);
    arena.step(287);
    assert!(!arena.player().motion.sprinting);
    assert_eq!(
        arena.player().motion.dash_remaining,
        Duration::from_millis(10)
    );
    arena.pad(GamepadButton::East, true);
    arena.step(1);
    near(arena.pose().translation.x - stopped.x, BODY.y, 0.0001);
    assert_eq!(arena.pose().translation.z, stopped.z);

    arena.axis(GamepadAxis::LeftStickY, 1.0);
    arena.step(10);
    near(arena.pose().translation.z, stopped.z - walked, 0.0001);
}

#[test]
fn tap_jumps_half_height_and_charge_jumps_double_then_allows_one_air_jump() {
    let mut arena = Arena::new(0);
    arena.keyboard(KeyCode::Space, true);
    arena.step(99);
    assert_eq!(arena.pose().translation.y, 0.0);
    arena.keyboard(KeyCode::Space, false);
    arena.step(34);
    near(arena.pose().translation.y, BODY.y * 0.5, 0.001);
    arena.step(50);
    assert_eq!(arena.pose().translation.y, 0.0);

    arena.pad(GamepadButton::South, true);
    arena.step(100);
    assert_eq!(arena.pose().translation.y, 0.0);
    arena.step(48);
    near(arena.pose().translation.y, BODY.y, 0.002);

    arena.pad(GamepadButton::South, false);
    arena.step(1);
    arena.pad(GamepadButton::South, true);
    arena.step(1);
    arena.pad(GamepadButton::South, false);
    arena.step(33);
    near(arena.pose().translation.y, BODY.y * 1.5, 0.01);

    arena.pad(GamepadButton::South, true);
    arena.step(1);
    arena.pad(GamepadButton::South, false);
    arena.step(25);
    assert!(arena.pose().translation.y < BODY.y * 1.5);
    arena.step(70);
    assert_eq!(arena.pose().translation.y, 0.0);
    arena.pad(GamepadButton::South, true);
    arena.step(1);
    arena.pad(GamepadButton::South, false);
    arena.step(34);
    near(arena.pose().translation.y, BODY.y * 0.5, 0.001);
}

#[test]
fn a_release_at_the_charge_threshold_launches_the_high_jump() {
    let mut arena = Arena::new(0);
    arena.keyboard(KeyCode::Space, true);
    arena.step(100);
    arena.keyboard(KeyCode::Space, false);
    arena.step(48);
    near(arena.pose().translation.y, BODY.y, 0.002);
}

#[test]
fn diagonal_jump_uses_dash_then_jump_and_rearms_on_landing() {
    let mut arena = Arena::new(0);
    arena.pad(GamepadButton::East, true);
    arena.step(1);
    let dashed = arena.pose().translation;
    assert_eq!(dashed, Vec3::NEG_Z * BODY.y);
    arena.keyboard(KeyCode::Space, true);
    arena.step(1);
    assert!(arena.inputs().just_pressed(&Action::DiagonalJump));
    arena.step(15);
    let jumping = arena.pose().translation;
    assert!(jumping.y > 0.0 && jumping.z < dashed.z);

    // Remove the cooldown to exercise the once-per-airtime rule independently.
    arena
        .app
        .world_mut()
        .get_mut::<Player>(arena.player)
        .unwrap()
        .motion
        .dash_remaining = Duration::ZERO;
    arena.pad(GamepadButton::East, false);
    arena.keyboard(KeyCode::Space, false);
    arena.step(1);
    arena.pad(GamepadButton::East, true);
    arena.step(1);
    arena.keyboard(KeyCode::Space, true);
    arena.step(1);
    assert!(arena.inputs().just_pressed(&Action::DiagonalJump));
    arena.step(60);
    assert_eq!(arena.pose().translation.y, 0.0);

    arena.pad(GamepadButton::East, false);
    arena.keyboard(KeyCode::Space, false);
    arena.step(300);
    arena.pad(GamepadButton::East, true);
    arena.step(1);
    arena.keyboard(KeyCode::Space, true);
    arena.step(10);
    assert!(arena.pose().translation.y > 0.0);
}

#[test]
fn expired_or_failed_dash_does_not_start_a_diagonal_jump() {
    let mut arena = Arena::new(0);
    arena.pad(GamepadButton::East, true);
    arena.step(COMBO_WINDOW.as_millis() as usize / 10 + 1);
    arena.keyboard(KeyCode::Space, true);
    arena.step(2);
    assert!(!arena.inputs().pressed(&Action::DiagonalJump));
    assert_eq!(arena.pose().translation.y, 0.0);
    arena.keyboard(KeyCode::Space, false);
    arena.pad(GamepadButton::East, false);
    arena.step(80);

    arena.pad(GamepadButton::East, true);
    arena.step(1);
    arena.keyboard(KeyCode::Space, true);
    arena.step(1);
    assert!(arena.inputs().just_pressed(&Action::DiagonalJump));
    arena.step(1);
    assert_eq!(arena.pose().translation.y, 0.0);
}

#[test]
fn camera_stays_behind_left_shoulder_and_zoom_tracks_buttons_and_trigger_threshold() {
    let mut arena = Arena::new(0);
    arena.mouse(MouseButton::Right, true);
    arena.step(1);
    assert!(arena.inputs().pressed(&Action::Zoom));
    arena.mouse(MouseButton::Right, false);
    arena.axis(GamepadAxis::LeftZ, 0.49);
    arena.step(1);
    assert!(!arena.inputs().pressed(&Action::Zoom));
    arena.axis(GamepadAxis::LeftZ, 0.7);
    arena.axis(GamepadAxis::RightStickX, 0.8);
    arena.step(30);
    assert!(arena.inputs().pressed(&Action::Zoom));
    assert_ne!(arena.pose().rotation, Quat::IDENTITY);
    let pose = arena.pose();
    let normal = arena.camera(false);
    let zoom = arena.camera(true);
    for camera in [normal, zoom] {
        let local = pose.rotation.inverse() * (camera.translation - pose.translation);
        assert!(local.x < 0.0 && local.y > BODY.y && local.z > 0.0);
        assert!(camera.forward().dot(*pose.forward()) > 0.99);
    }
    assert!(
        zoom.translation.distance(pose.translation) < normal.translation.distance(pose.translation)
    );
    arena.axis(GamepadAxis::LeftZ, 0.0);
    arena.step(1);
    assert!(arena.inputs().just_released(&Action::Zoom));
}

#[test]
fn mouse_and_right_stick_pitch_the_camera_without_tilting_the_player() {
    let mut arena = Arena::new(0);
    let initial = arena.camera(false);
    arena.mouse_motion(Vec2::new(0.0, -70.0));
    arena.step(1);
    let up = arena.camera(false);
    assert!(up.forward().y > 0.0);
    assert_eq!(up.translation, initial.translation);
    assert_eq!(arena.pose().rotation, Quat::IDENTITY);

    arena.axis(GamepadAxis::RightStickY, -1.0);
    arena.step(20);
    let down = arena.camera(true);
    assert!(down.forward().y < 0.0);
    arena.step(150);
    assert!(arena.camera(false).forward().y > -1.0);
    assert_eq!(arena.pose().rotation, Quat::IDENTITY);
    arena.mouse(MouseButton::Left, true);
    arena.step(1);
    near(arena.shots()[0].end.y, 0.0, 0.0001);
}

#[test]
fn body_hits_take_three_shots_and_only_the_first_zombie_is_hit() {
    let mut arena = Arena::new(0);
    let first = arena.add_zombie(Vec3::new(-1.02, 0.0, -7.0));
    let second = arena.add_zombie(Vec3::new(-1.02, 0.0, -12.0));
    let outside_aim = arena.add_zombie(Vec3::new(3.5, 0.0, -9.0));
    arena.set_horde(3);
    assert_eq!(
        arena.app.world().get::<Zombie>(first).unwrap().health,
        ZOMBIE_HEALTH
    );

    arena.aim_at_height(Vec3::new(
        -1.02,
        ZOMBIE_BODY.y * (CRITICAL_HIT_HEIGHT - 0.03),
        -7.0,
    ));
    arena.mouse(MouseButton::Left, true);
    arena.step(1);
    assert_eq!(arena.app.world().get::<Zombie>(first).unwrap().health, 2);
    assert_eq!(arena.player().kills, 0);
    assert!(arena.pickups().is_empty());
    let shot = arena.shots().pop().unwrap();
    assert_eq!(shot.muzzle.x, GUN_OFFSET.x);
    assert!(shot.end.z < -6.0 && shot.end.z > -8.0);

    arena.step(5);
    assert_eq!(arena.app.world().get::<Zombie>(first).unwrap().health, 2);
    arena.mouse(MouseButton::Left, false);
    arena.step(1);
    arena.keyboard(KeyCode::ShiftRight, true);
    arena.step(1);
    assert_eq!(arena.app.world().get::<Zombie>(first).unwrap().health, 1);
    assert_eq!(arena.player().kills, 0);

    arena.keyboard(KeyCode::ShiftRight, false);
    arena.axis(GamepadAxis::RightZ, 0.4);
    arena.step(1);
    assert!(!arena.inputs().pressed(&Action::Shoot));
    arena.axis(GamepadAxis::RightZ, 0.8);
    arena.step(1);
    assert!(arena.inputs().just_pressed(&Action::Shoot));
    assert_eq!(arena.player().kills, 1);
    assert!(arena.app.world().get_entity(first).is_err());
    assert_eq!(
        arena.app.world().get::<Zombie>(second).unwrap().health,
        ZOMBIE_HEALTH
    );
    assert_eq!(
        arena.app.world().get::<Zombie>(outside_aim).unwrap().health,
        ZOMBIE_HEALTH
    );
    let remaining = arena.zombies();
    assert_eq!(remaining.len(), 3);
    assert_eq!(arena.pickups().len(), 1);
    let camera = arena.camera(false);
    assert!(
        remaining
            .iter()
            .any(|(_, position)| camera.translation.distance(*position) > FOG_END + BODY.y)
    );
}

#[test]
fn a_critical_hit_kills_in_one_shot_and_the_damage_number_rises_then_falls() {
    let mut arena = Arena::new(0);
    let position = Vec3::new(-1.02, 0.0, -10.0);
    let zombie = arena.add_zombie(position);
    arena.set_horde(1);
    arena.aim_at_height(position + Vec3::Y * ZOMBIE_BODY.y * (CRITICAL_HIT_HEIGHT + 0.06));

    arena.mouse(MouseButton::Left, true);
    arena.step(1);
    let shot = arena.shots().pop().unwrap();
    assert!(shot.end.y >= ZOMBIE_BODY.y * CRITICAL_HIT_HEIGHT && shot.end.y <= ZOMBIE_BODY.y);
    assert!(arena.app.world().get_entity(zombie).is_err());
    assert_eq!(arena.app.world().resource::<Horde>().target, 2);
    let world = arena.app.world_mut();
    let (indicator, damage) = world
        .query::<(Entity, &FloatingIndicator)>()
        .single(world)
        .unwrap();
    assert_eq!(damage.amount, 3);
    let start = damage.position.y;

    arena.step(10);
    assert!(
        arena
            .app
            .world()
            .get::<FloatingIndicator>(indicator)
            .unwrap()
            .position
            .y
            > start
    );
    arena.step(40);
    let falling = arena
        .app
        .world()
        .get::<FloatingIndicator>(indicator)
        .unwrap()
        .position
        .y;
    assert!(falling < start && falling > 0.0);
    arena.step(50);
    assert!(arena.app.world().get_entity(indicator).is_err());
}

#[test]
fn zombies_chase_and_each_ticks_contact_damage_until_death_and_restart() {
    let mut arena = Arena::new(0);
    arena.set_horde(2);
    let follower = arena.add_zombie(Vec3::new(0.0, 0.0, -3.0));
    arena.add_zombie(Vec3::ZERO);
    arena.step(1);
    assert_eq!(arena.player().health, 90);
    arena.step(99);
    assert_eq!(arena.player().health, 90);
    assert!(
        arena
            .app
            .world()
            .get::<Transform>(follower)
            .unwrap()
            .translation
            .z
            > -3.0
    );
    arena.step(1);
    assert_eq!(arena.player().health, 80);
    arena.step(9);
    assert_eq!(arena.player().health, 70);

    // Briefly leaving contact preserves each zombie's cooldown.
    arena
        .app
        .world_mut()
        .get_mut::<Transform>(arena.player)
        .unwrap()
        .translation
        .y = 3.0;
    arena.step(1);
    arena
        .app
        .world_mut()
        .get_mut::<Transform>(arena.player)
        .unwrap()
        .translation
        .y = 0.0;
    arena.step(1);
    assert_eq!(arena.player().health, 70);
    arena.step(98);
    assert_eq!(arena.player().health, 50);
    arena.step(300);
    assert_eq!(arena.player().health, 0);
    arena.keyboard(KeyCode::KeyW, true);
    arena.step(10);
    assert_eq!(arena.pose().translation, Vec3::ZERO);
    arena.pad(GamepadButton::Start, true);
    arena.step(1);
    assert_eq!(arena.player().health, MAX_HEALTH);
    assert_eq!(arena.zombies().len(), 1);
    assert!(
        arena
            .zombies()
            .iter()
            .all(|(_, pose)| pose.length() >= 10.0)
    );
}

#[test]
fn overlapping_zombies_separate_and_stay_separated_while_chasing() {
    let mut arena = Arena::new(0);
    arena.set_horde(8);
    for _ in 0..8 {
        arena.add_zombie(Vec3::new(0.0, 0.0, -4.0));
    }
    for steps in [1, 50, 50, 50] {
        arena.step(steps);
        let zombies = arena.zombies();
        assert_eq!(zombies.len(), 8);
        for (index, &(_, position)) in zombies.iter().enumerate() {
            assert_eq!(position.y, 0.0);
            for &(_, other) in &zombies[..index] {
                let overlap = (ZOMBIE_BODY - (position - other).abs()) / ZOMBIE_BODY;
                assert!(overlap.x <= 0.80001 || overlap.z <= 0.80001);
            }
        }
    }
}

#[test]
fn pause_waits_for_button_release_and_blocks_held_movement_on_resume() {
    let mut arena = Arena::new(1);
    arena.keyboard(KeyCode::Escape, true);
    arena.keyboard(KeyCode::KeyW, true);
    arena.step(20);
    assert_eq!(arena.pose().translation, Vec3::ZERO);
    let paused_zombies = arena.zombies();
    arena.keyboard(KeyCode::Escape, false);
    arena.step(10);
    assert_eq!(arena.zombies(), paused_zombies);
    arena.keyboard(KeyCode::Escape, true);
    arena.step(5);
    assert_eq!(arena.pose().translation, Vec3::ZERO);
    assert_ne!(arena.zombies(), paused_zombies);

    arena.keyboard(KeyCode::KeyW, false);
    arena.step(1);
    arena.keyboard(KeyCode::KeyW, true);
    arena.step(1);
    assert!(arena.pose().translation.z < 0.0);
}

#[test]
fn horde_advances_at_its_kill_goal_and_resets_the_kill_counter() {
    assert_eq!(Horde::default().target, 1);
    let mut arena = Arena::new(1);
    assert_eq!(arena.zombies().len(), 1);
    for (wave, next_wave, remaining_kills) in
        [(1, 2, 0), (2, 3, 0), (3, 4, 0), (4, 4, 1), (4, 5, 0)]
    {
        let current = arena.zombies();
        assert_eq!(current.len(), wave);
        // Bring exactly one of the current wave's zombies into the reticle.
        let target = current[0].0;
        arena
            .app
            .world_mut()
            .get_mut::<Transform>(target)
            .unwrap()
            .translation = Vec3::new(-1.02, 0.0, -9.0);
        arena.aim_at_height(Vec3::new(
            -1.02,
            ZOMBIE_BODY.y * (CRITICAL_HIT_HEIGHT + 0.06),
            -9.0,
        ));
        arena.mouse(MouseButton::Left, true);
        arena.step(1);
        assert!(arena.app.world().get_entity(target).is_err());
        assert_eq!(arena.player().kills, remaining_kills, "wave {wave}");
        assert_eq!(arena.app.world().resource::<Horde>().target, next_wave);
        assert_eq!(arena.zombies().len(), next_wave);
        let camera = arena.camera(false);
        assert!(
            arena
                .zombies()
                .iter()
                .all(|(_, pose)| camera.translation.distance(*pose) > FOG_END)
        );
        arena.mouse(MouseButton::Left, false);
        arena.step(1);
    }
}

#[test]
fn count_cheats_require_eight_new_presses_and_work_on_keyboard_and_controller() {
    use GamepadButton as Pad;
    use KeyCode as Key;
    let mut arena = Arena::new(1);
    let goal = |arena: &Arena| arena.app.world().resource::<Horde>().next;
    let more = [
        Key::ArrowUp,
        Key::ArrowUp,
        Key::ArrowRight,
        Key::ArrowDown,
        Key::ArrowLeft,
        Key::ArrowDown,
        Key::ArrowRight,
        Key::ArrowUp,
    ];
    arena.keyboard(more[0], true);
    arena.step(25);
    assert_eq!(goal(&arena), 1);
    arena.keyboard(more[0], false);
    arena.step(1);
    for (index, key) in more.into_iter().enumerate().skip(1) {
        arena.keyboard(key, true);
        arena.step(1);
        assert_eq!(goal(&arena), if index == 7 { 2 } else { 1 });
        arena.keyboard(key, false);
        arena.step(1);
    }

    // Let the first step time out, then enter only the rest of the sequence.
    let fewer = [
        Pad::DPadDown,
        Pad::DPadDown,
        Pad::DPadLeft,
        Pad::DPadUp,
        Pad::DPadRight,
        Pad::DPadUp,
        Pad::DPadLeft,
        Pad::DPadDown,
    ];
    arena.pad(fewer[0], true);
    arena.step(1);
    arena.pad(fewer[0], false);
    arena.step(95);
    for button in fewer.into_iter().skip(1) {
        arena.pad(button, true);
        arena.step(1);
        arena.pad(button, false);
        arena.step(1);
    }
    assert_eq!(goal(&arena), 2);

    // Clear any partial sequence and verify the complete code and minimum count.
    arena.step(95);
    for _ in 0..2 {
        for button in fewer {
            arena.pad(button, true);
            arena.step(1);
            arena.pad(button, false);
            arena.step(1);
        }
        assert_eq!(goal(&arena), 1);
    }
    assert_eq!(arena.zombies().len(), 1);
}

#[test]
fn held_scout_routes_movement_and_its_release_credits_every_nearby_zombie() {
    use game::{BLAST_RADIUS, Scout, ScoutBlast};

    let mut arena = Arena::new(0);
    let scout = |arena: &mut Arena| {
        let world = arena.app.world_mut();
        let mut drones = world.query_filtered::<&Transform, With<Scout>>();
        drones.single(world).ok().copied()
    };

    arena.keyboard(KeyCode::KeyQ, true);
    arena.keyboard(KeyCode::KeyW, true);
    arena.step(1);
    let launch = scout(&mut arena).unwrap().translation;
    assert_eq!(arena.inputs().get_dual_value(&Action::Move), Vec2::ZERO);
    assert_eq!(arena.inputs().get_dual_value(&Action::ScoutMove), Vec2::Y);
    assert_eq!(arena.pose().translation, Vec3::ZERO);
    arena.step(12);
    assert!(scout(&mut arena).unwrap().translation.z < launch.z - 1.0);

    // Holding the second button keeps the same scout alive after Q is released.
    arena.pad(GamepadButton::LeftTrigger, true);
    arena.keyboard(KeyCode::KeyQ, false);
    arena.keyboard(KeyCode::KeyW, false);
    arena.axis(GamepadAxis::LeftStickX, 0.75);
    arena.step(10);
    let center = scout(&mut arena).unwrap().translation.with_y(0.0);
    assert!(center.x > 0.6);
    assert_eq!(arena.pose().translation, Vec3::ZERO);
    assert_eq!(arena.inputs().get_dual_value(&Action::Move), Vec2::ZERO);

    let near_one = arena.add_zombie(center);
    let near_two = arena.add_zombie(center + Vec3::X * (BLAST_RADIUS - 0.1));
    let far = arena.add_zombie(center + Vec3::Z * (BLAST_RADIUS + 0.1));
    arena.set_horde(3);
    arena
        .app
        .world_mut()
        .get_mut::<Player>(arena.player)
        .unwrap()
        .kills = 2;
    arena.pad(GamepadButton::LeftTrigger, false);
    arena.step(1);

    assert!(scout(&mut arena).is_none());
    assert_eq!(arena.inputs().get_dual_value(&Action::Move), Vec2::X * 0.75);
    assert_eq!(
        arena.inputs().get_dual_value(&Action::ScoutMove),
        Vec2::ZERO
    );
    assert!(arena.pose().translation.x > 0.0);
    let world = arena.app.world_mut();
    assert!(world.get_entity(near_one).is_err());
    assert!(world.get_entity(near_two).is_err());
    assert!(world.get_entity(far).is_ok());
    assert_eq!(world.resource::<Horde>().target, 4);
    let blasts: Vec<_> = world
        .resource_mut::<Messages<ScoutBlast>>()
        .drain()
        .collect();
    assert_eq!(blasts.len(), 1);
    assert_eq!(blasts[0].center, center);
    assert_eq!(arena.player().kills, 1);
    assert_eq!(arena.zombies().len(), 4);
    assert_eq!(arena.pickups().len(), 2);
    arena.step(3);
    assert!(
        arena
            .app
            .world_mut()
            .resource_mut::<Messages<ScoutBlast>>()
            .drain()
            .next()
            .is_none()
    );
}

#[test]
fn controller_can_launch_the_scout_and_pausing_cancels_it_without_blasting() {
    use game::{Scout, ScoutBlast};
    let mut arena = Arena::new(0);
    let scout_count = |arena: &mut Arena| {
        let world = arena.app.world_mut();
        world
            .query_filtered::<Entity, With<Scout>>()
            .iter(world)
            .count()
    };
    arena.pad(GamepadButton::LeftTrigger, true);
    arena.step(1);
    assert_eq!(scout_count(&mut arena), 1);
    arena.keyboard(KeyCode::Escape, true);
    arena.step(1);
    assert_eq!(scout_count(&mut arena), 0);
    arena.pad(GamepadButton::LeftTrigger, false);
    arena.step(1);
    assert!(
        arena
            .app
            .world_mut()
            .resource_mut::<Messages<ScoutBlast>>()
            .drain()
            .next()
            .is_none()
    );
}

#[test]
fn controls_menu_repeats_navigation_rebinds_a_primary_button_and_resets_it() {
    use game::menu::{ControlsMenu, primary_label};

    let mut arena = Arena::new(0);
    let tap = |arena: &mut Arena, button| {
        arena.keyboard(button, true);
        arena.step(1);
        arena.keyboard(button, false);
        arena.step(1);
    };
    let selected = |arena: &Arena| arena.app.world().resource::<ControlsMenu>().selected;

    tap(&mut arena, KeyCode::Escape);
    tap(&mut arena, KeyCode::Tab);
    assert!(arena.app.world().resource::<ControlsMenu>().open);
    arena.axis(GamepadAxis::LeftStickY, -0.9);
    arena.step(1);
    assert_eq!(selected(&arena), 1);
    arena.step(33);
    assert_eq!(selected(&arena), 1);
    arena.step(1);
    assert_eq!(selected(&arena), 2);
    arena.step(11);
    assert_eq!(selected(&arena), 3);
    arena.axis(GamepadAxis::LeftStickY, 0.0);
    arena.step(1);
    tap(&mut arena, KeyCode::Escape);
    tap(&mut arena, KeyCode::Tab);
    assert_eq!(selected(&arena), 0);

    // The capture baseline ignores this held button until it is pressed again.
    arena.keyboard(KeyCode::KeyJ, true);
    tap(&mut arena, KeyCode::Enter);
    assert!(arena.app.world().resource::<ControlsMenu>().capturing);
    assert_eq!(primary_label(arena.inputs(), Action::Jump), "Space");
    arena.keyboard(KeyCode::KeyJ, false);
    arena.step(1);
    tap(&mut arena, KeyCode::KeyJ);
    let menu = arena.app.world().resource::<ControlsMenu>();
    assert!(!menu.capturing);
    assert!(menu.text(arena.inputs()).contains("Jump uses J."));
    assert_eq!(primary_label(arena.inputs(), Action::Jump), "J");

    tap(&mut arena, KeyCode::Escape);
    tap(&mut arena, KeyCode::Escape);
    tap(&mut arena, KeyCode::Space);
    assert_eq!(arena.pose().translation.y, 0.0);
    tap(&mut arena, KeyCode::KeyJ);
    arena.step(8);
    assert!(arena.pose().translation.y > 0.0);
    arena.step(70);
    arena.pad(GamepadButton::South, true);
    arena.step(1);
    arena.pad(GamepadButton::South, false);
    arena.step(8);
    assert!(arena.pose().translation.y > 0.0);

    tap(&mut arena, KeyCode::Escape);
    tap(&mut arena, KeyCode::Tab);
    tap(&mut arena, KeyCode::Backspace);
    assert_eq!(primary_label(arena.inputs(), Action::Jump), "Space");
}

#[test]
fn cancelling_capture_returns_to_controls_without_rebinding_or_unpausing() {
    use game::menu::{ControlsMenu, primary_label};

    let mut arena = Arena::new(0);
    for button in [
        KeyCode::Escape,
        KeyCode::Tab,
        KeyCode::Enter,
        KeyCode::Escape,
    ] {
        arena.keyboard(button, true);
        arena.step(1);
        arena.keyboard(button, false);
        arena.step(1);
    }
    assert_eq!(primary_label(arena.inputs(), Action::Jump), "Space");
    let menu = arena.app.world().resource::<ControlsMenu>();
    assert!(menu.open);
    assert!(!menu.capturing);
    arena.keyboard(KeyCode::KeyW, true);
    arena.step(5);
    assert_eq!(arena.pose().translation, Vec3::ZERO);
}

#[test]
fn ghost_replays_the_player_motion_with_recorded_timing_and_leaves_the_live_map_alone() {
    use game::replay::{Ghost, Replay};

    let mut arena = Arena::new(0);
    let ghost_pose = |arena: &mut Arena| {
        let world = arena.app.world_mut();
        world
            .query_filtered::<&Transform, With<Ghost>>()
            .single(world)
            .ok()
            .copied()
    };

    arena.keyboard(KeyCode::F9, true);
    arena.step(1);
    assert!(
        arena
            .app
            .world()
            .resource::<Replay>()
            .status(false)
            .contains("Recording")
    );
    let start = arena.pose();
    arena.keyboard(KeyCode::F9, false);
    arena.keyboard(KeyCode::KeyW, true);
    arena.axis(GamepadAxis::RightStickX, 0.65);
    let mut timeline = Vec::new();
    for frame in 0..18 {
        match frame {
            2 => arena.pad(GamepadButton::LeftThumb, true),
            3 => arena.pad(GamepadButton::LeftThumb, false),
            5 => arena.keyboard(KeyCode::Space, true),
            10 => arena.keyboard(KeyCode::Space, false),
            17 => arena.keyboard(KeyCode::F9, true),
            _ => {}
        }
        let delta = if frame % 2 == 0 { 25 } else { 10 };
        arena
            .app
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                delta,
            )));
        arena.step(1);
        timeline.push(arena.pose());
    }

    arena.keyboard(KeyCode::F9, false);
    arena.keyboard(KeyCode::KeyW, false);
    arena.axis(GamepadAxis::RightStickX, 0.0);
    arena.keyboard(KeyCode::F10, true);
    arena
        .app
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(7)));
    arena.step(1);
    assert_eq!(ghost_pose(&mut arena), Some(start));

    arena.keyboard(KeyCode::F10, false);
    arena.keyboard(KeyCode::KeyS, true);
    for expected in timeline {
        arena.step(1);
        let actual = ghost_pose(&mut arena).unwrap();
        assert!(
            actual.translation.abs_diff_eq(expected.translation, 0.0001),
            "{actual:?} != {expected:?}"
        );
        assert!(actual.rotation.abs_diff_eq(expected.rotation, 0.0001));
    }
    assert_ne!(ghost_pose(&mut arena), Some(arena.pose()));
    arena.step(1);
    assert!(ghost_pose(&mut arena).is_none());
    assert_eq!(arena.player().kills, 0);
}

#[test]
fn pausing_saves_the_completed_recorded_steps_and_stops_a_playing_ghost() {
    use game::replay::{Ghost, Replay};

    let mut arena = Arena::new(0);
    let tap = |arena: &mut Arena, button| {
        arena.keyboard(button, true);
        arena.step(1);
        arena.keyboard(button, false);
        arena.step(1);
    };
    let ghost_pose = |arena: &mut Arena| {
        let world = arena.app.world_mut();
        world
            .query_filtered::<&Transform, With<Ghost>>()
            .single(world)
            .ok()
            .copied()
    };

    tap(&mut arena, KeyCode::F9);
    arena.keyboard(KeyCode::KeyD, true);
    arena.step(5);
    let paused_at = arena.pose();
    tap(&mut arena, KeyCode::Escape);
    assert_eq!(arena.pose(), paused_at);
    assert_eq!(
        arena.app.world().resource::<Replay>().status(false),
        "F9 Record  ·  F10 Play ghost"
    );

    arena.keyboard(KeyCode::KeyD, false);
    tap(&mut arena, KeyCode::Escape);
    arena.keyboard(KeyCode::F10, true);
    arena.step(1);
    assert_eq!(ghost_pose(&mut arena), Some(Transform::default()));
    arena.keyboard(KeyCode::F10, false);
    arena.step(6);
    assert_eq!(ghost_pose(&mut arena), Some(paused_at));
    arena.step(1);
    assert!(ghost_pose(&mut arena).is_none());

    tap(&mut arena, KeyCode::F10);
    assert!(ghost_pose(&mut arena).is_some());
    tap(&mut arena, KeyCode::Escape);
    assert!(ghost_pose(&mut arena).is_none());
}

#[test]
fn missed_shots_spend_ammo_and_an_empty_gun_cannot_shoot() {
    let mut arena = Arena::new(0);
    assert_eq!(arena.player().ammo, STARTING_AMMO);
    for remaining in (0..STARTING_AMMO).rev() {
        arena.mouse(MouseButton::Left, true);
        arena.step(1);
        assert_eq!(arena.player().ammo, remaining);
        assert_eq!(arena.shots().len(), 1);
        arena.mouse(MouseButton::Left, false);
        arena.step(1);
    }
    arena.mouse(MouseButton::Left, true);
    arena.step(1);
    assert_eq!(arena.player().ammo, 0);
    assert!(arena.shots().is_empty());
    arena.keyboard(KeyCode::Enter, true);
    arena.step(1);
    assert_eq!(arena.player().ammo, STARTING_AMMO);
}

#[test]
fn an_empty_gun_can_smack_for_one_with_a_full_cooldown() {
    let mut arena = Arena::new(0);
    let near = arena.add_zombie(Vec3::new(0.0, 0.0, -1.5));
    let behind = arena.add_zombie(Vec3::new(0.0, 0.0, 1.25));
    let far = arena.add_zombie(Vec3::new(0.0, 0.0, -9.0));
    arena.set_horde(3);
    arena
        .app
        .world_mut()
        .get_mut::<Player>(arena.player)
        .unwrap()
        .ammo = 0;

    arena.keyboard(KeyCode::KeyF, true);
    arena.step(1);
    assert_eq!(arena.zombie_health(near), 2);
    assert_eq!(arena.zombie_health(behind), 3);
    assert_eq!(arena.zombie_health(far), 3);
    assert_eq!(arena.player().smack_remaining, SMACK_COOLDOWN);

    arena.keyboard(KeyCode::KeyF, false);
    arena.step(147);
    arena.keyboard(KeyCode::KeyF, true);
    arena.step(1);
    assert_eq!(arena.zombie_health(near), 2);
    assert_eq!(arena.player().smack_remaining, Duration::from_millis(20));
    arena.keyboard(KeyCode::KeyF, false);
    arena.step(1);
    arena.pad(GamepadButton::West, true);
    arena.step(1);
    assert_eq!(arena.zombie_health(near), 1);
    assert_eq!(arena.player().smack_remaining, SMACK_COOLDOWN);
    assert_eq!(arena.player().ammo, 0);

    arena.pad(GamepadButton::West, false);
    arena.step(149);
    arena.keyboard(KeyCode::KeyF, true);
    arena.step(1);
    assert!(!arena.has_entity(near));
    assert!(arena.has_entity(behind) && arena.has_entity(far));
    assert_eq!(arena.player().kills, 1);
    assert_eq!(arena.pickups().len(), 1);
}

#[test]
fn loot_rolls_have_the_requested_conditional_odds() {
    let mut counts = [0; 4];
    for roll in 0..LOOT_OUTCOMES {
        let index = match Pickup::from_roll(roll) {
            Pickup::Ammo(1) => 0,
            Pickup::Ammo(3) => 1,
            Pickup::Health(5) => 2,
            Pickup::Health(10) => 3,
            pickup => panic!("Unexpected loot {pickup:?}"),
        };
        counts[index] += 1;
    }
    assert_eq!(counts, [1615, 285, 95, 5]);
}

#[test]
fn ammo_requires_a_fresh_pickup_press_while_aimed_and_in_range() {
    let mut arena = Arena::new(0);
    let near_pos = Vec3::new(-1.02, PICKUP_SIZE * 0.5, -1.9);
    let far_pos = Vec3::new(-1.02, PICKUP_SIZE * 0.5, -6.0);
    let ammo = arena.add_pickup(Pickup::Ammo(3), near_pos);
    let far = arena.add_pickup(Pickup::Ammo(1), far_pos);

    arena.keyboard(KeyCode::KeyE, true);
    arena.step(1);
    assert!(arena.has_entity(ammo));
    arena.keyboard(KeyCode::KeyE, false);
    arena.aim_at_height(far_pos);
    arena.keyboard(KeyCode::KeyE, true);
    arena.step(1);
    assert!(arena.has_entity(far));
    assert_eq!(arena.app.world().resource::<AimedPickup>().0, None);

    arena.aim_at_height(near_pos);
    assert_eq!(
        arena.app.world().resource::<AimedPickup>().0,
        Some(Pickup::Ammo(3))
    );
    assert_eq!(arena.player().ammo, STARTING_AMMO);
    assert!(arena.has_entity(ammo));
    arena.keyboard(KeyCode::KeyE, false);
    arena.step(1);
    arena.pad(GamepadButton::North, true);
    arena.step(1);
    assert_eq!(arena.player().ammo, STARTING_AMMO + 3);
    assert!(!arena.has_entity(ammo));
    assert!(arena.has_entity(far));

    let world = arena.app.world_mut();
    let indicator = world.query::<&FloatingIndicator>().single(world).unwrap();
    assert_eq!((indicator.kind, indicator.amount), (IndicatorKind::Ammo, 3));
}

#[test]
fn a_zombie_in_the_way_does_not_block_aimed_pickups() {
    let mut arena = Arena::new(0);
    let position = Vec3::new(-1.02, PICKUP_SIZE * 0.5, -2.0);
    let ammo = arena.add_pickup(Pickup::Ammo(1), position);
    let zombie = arena.add_zombie(Vec3::new(-1.02, 0.0, 0.0));
    arena.set_horde(1);
    arena.aim_at_height(position);
    assert_eq!(
        arena.app.world().resource::<AimedPickup>().0,
        Some(Pickup::Ammo(1))
    );

    arena.keyboard(KeyCode::KeyE, true);
    arena.step(1);
    assert_eq!(arena.player().ammo, STARTING_AMMO + 1);
    assert!(!arena.has_entity(ammo));
    assert_eq!(arena.zombie_health(zombie), ZOMBIE_HEALTH);
}

#[test]
fn health_pickups_heal_by_their_roll_and_cap_at_full_health() {
    for (before, percent, after, gained) in [
        (80, 5, 85, 5),
        (80, 10, 90, 10),
        (98, 10, 100, 2),
        (100, 5, 100, 0),
    ] {
        let mut arena = Arena::new(0);
        arena
            .app
            .world_mut()
            .get_mut::<Player>(arena.player)
            .unwrap()
            .health = before;
        let position = Vec3::new(-1.02, PICKUP_SIZE * 0.5, -2.0);
        let pickup = arena.add_pickup(Pickup::Health(percent), position);
        arena.aim_at_height(position);
        arena.keyboard(KeyCode::KeyE, true);
        arena.step(1);
        assert_eq!(arena.player().health, after);
        assert_eq!(arena.has_entity(pickup), gained == 0);

        let world = arena.app.world_mut();
        let indicators: Vec<_> = world
            .query::<&FloatingIndicator>()
            .iter(world)
            .map(|indicator| (indicator.kind, indicator.amount))
            .collect();
        if gained == 0 {
            assert!(indicators.is_empty());
        } else {
            assert_eq!(indicators, [(IndicatorKind::Health, gained)]);
        }
    }
}
