use cat_cursor::cat::{Cat, Input, wrap};
use glam::Vec2;

#[test]
fn reversals_keep_one_arc_and_vertical_chases_stay_in_lane() {
    for hz in [60i32, 120] {
        for speed in [60.0, 90.0, 180.0, 300.0, 480.0, 900.0] {
            for axis in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
                let mut cat = Cat::new(Vec2::ZERO);
                let dt = 1.0 / hz as f32;
                let mut turns = 0.0;
                let n = if speed < 120.0 { 2 * hz } else { hz * 3 / 5 };
                for i in -n..=n {
                    let point = axis * (n - i.abs()) as f32 * speed * dt;
                    let prev = cat.facing();
                    cat.update(dt, Input::at(point));
                    if i > 0 {
                        turns += wrap(cat.facing() - prev).abs();
                    }
                }
                let msg = format!("{axis} at {speed}, {hz} Hz, {} degrees", turns.to_degrees());
                assert!(turns.to_degrees() < 215., "{msg}");
                assert!(Vec2::from_angle(cat.facing()).dot(-axis) > 0.85, "{msg}");
                if axis.x == 0.0 {
                    assert!(cat.screen().x.abs() < 3., "{msg}");
                }
            }
        }
    }
}

#[test]
fn big_jumps_leave_room_for_a_dash() {
    let mut cat = Cat::new(Vec2::ZERO);
    let ptr = Vec2::new(620.0, 0.0);
    for i in 1..=36 {
        cat.update(1.0 / 60.0, Input::at(ptr));
        if i == 6 {
            assert!((200.0..560.0).contains(&cat.screen().distance(ptr)));
        }
    }
    assert!(cat.screen().distance(ptr) < 48.0);
}

#[test]
fn three_close_clicks_make_three_contacts() {
    let mut cat = Cat::new(Vec2::ZERO);
    let mut count = 0;
    for i in 0..90 {
        let before = cat.impact;
        let mut input = Input::at(Vec2::ZERO);
        input.buttons[0] = matches!(i, 0 | 6 | 12);
        cat.update(1.0 / 60.0, input);
        if before < 0.5 && cat.impact > 0.5 {
            count += 1;
        }
    }
    assert_eq!(count, 3);
}

#[test]
fn repeating_volume_extends_the_call_while_tapping() {
    let mut cat = Cat::new(Vec2::ZERO);
    for i in 0..42 {
        let mut input = Input::at(Vec2::ZERO);
        input.volume = Some(cat_cursor::volume::Volume::key(cat_cursor::volume::Change::Up));
        input.buttons[0] = i == 18;
        cat.update(1.0 / 60.0, input);
        if i > 12 {
            assert!(cat.says().is_some_and(|(_, size)| size > 0.8));
        }
    }
    assert!(cat.facing().sin() > 0.7);
}

#[test]
fn optional_yarn_drops_bounces_and_leaves_the_overlay() {
    let mut cat = Cat::new(Vec2::ZERO);
    cat.yarn_enabled = true;
    let mut input = Input::at(Vec2::ZERO);
    input.buttons[0] = true;
    cat.update(1.0 / 60.0, input);
    for _ in 0..24 {
        input.pointer.x += 1.5;
        cat.update(1.0 / 60.0, input);
    }
    assert!(cat.yarn.unwrap().height > 10.0);
    input.buttons[0] = false;
    let mut landed = false;
    let mut bounced = false;
    for _ in 0..60 {
        cat.update(1.0 / 60.0, input);
        if let Some(yarn) = cat.yarn {
            landed |= yarn.height == 0.0;
            bounced |= landed && yarn.height > 0.5;
        }
    }
    assert!(bounced && cat.yarn.is_none());
}

#[test]
fn moving_again_interrupts_a_stretch() {
    let mut cat = Cat::new(Vec2::ZERO);
    cat.begin_stretch();
    for i in 0..40 {
        cat.update(1.0 / 60.0, Input::at(Vec2::X * (i as f32 * 4.0)));
    }
    assert!(cat.screen().x > 95.0);
}

#[test]
fn volume_decays_after_release_and_never_wakes_a_nested_cat() {
    use cat_cursor::volume::{Change, Volume};
    let mut cat = Cat::new(Vec2::ZERO);
    cat.go_to_nest(Vec2::new(160.0, 140.0));
    for _ in 0..180 {
        cat.update(1.0 / 60.0, Input::default());
    }
    assert!(cat.is_settled_in_nest());
    let key = Volume::key(Change::ToggleMute);
    cat.update(1.0 / 60.0, Input { volume: Some(key), ..Default::default() });
    assert_eq!(cat.volume, Some(key));
    assert!(cat.is_settled_in_nest());
    for _ in 0..80 {
        cat.update(1.0 / 60.0, Input::default());
    }
    assert!(cat.volume.is_none() && cat.is_settled_in_nest());
}

#[test]
fn horizontal_return_shows_the_face_before_the_back() {
    for side in [-1.0, 1.0] {
        let mut cat = Cat::new(Vec2::ZERO);
        for frame in -36_i32..=6 {
            let x = side * (36 - frame.abs()) as f32 * 8.0;
            cat.update(1.0 / 60.0, Input::at(Vec2::new(x, 0.0)));
        }
        assert!(cat.facing().sin() > 0.5);
    }
}

#[test]
fn a_short_scroll_unwinds_and_releases_the_paws() {
    for scroll in [-100.0, 100.0] {
        let mut cat = Cat::new(Vec2::ZERO);
        cat.update(1.0 / 60.0, Input { scroll, ..Input::default() });
        let mut peak = 0.0_f32;
        for _ in 0..36 {
            cat.update(1.0 / 60.0, Input::default());
            peak = peak.max(cat.ball);
        }
        assert!(peak > 0.5 && cat.ball < 0.05);
    }
}

#[test]
fn single_click_has_one_lift_and_one_contact_even_when_held() {
    for button in [0, 1] {
        for hz in [30, 60, 120] {
            for hold in [1, hz / 8, hz] {
                let mut cat = Cat::new(Vec2::ZERO);
                let dt = 1.0 / hz as f32;
                let mut lifts = 0;
                let mut contacts = 0;
                for frame in 0..(hold + hz) {
                    let mut input = Input::default();
                    input.buttons[button] = frame < hold;
                    let raised = cat.pose.paws[button].y > 3.0;
                    let hit = cat.impact > 0.45;
                    cat.update(dt, input);
                    lifts += usize::from(!raised && cat.pose.paws[button].y > 3.0);
                    contacts += usize::from(!hit && cat.impact > 0.45);
                    assert!(cat.tap[1 - button] == 0.0);
                }
                assert_eq!((lifts, contacts), (1, 1), "button {button}, {hz} Hz, held {hold}");
            }
        }
    }
}

#[test]
fn white_socks_performs_one_reach_or_one_meow_per_click() {
    use cat_cursor::pet::Pet;
    let pet = Pet::open(std::path::Path::new("examples/pets/lihua-socks")).unwrap();
    for button in [0, 1] {
        let mut cat = Cat::new(Vec2::ZERO);
        cat.set_manner(pet.manner.clone());
        let mut reaches = [0; 2];
        let mut calls = 0;
        for i in 0..120 {
            let mut input = Input::default();
            input.buttons[button] = i < 5;
            let before = cat.pose;
            let mouth = cat.mouth;
            cat.update(1.0 / 60.0, input);
            for (p, count) in reaches.iter_mut().enumerate() {
                *count += usize::from(before.paws[p].z < 27.0 && cat.pose.paws[p].z >= 27.0);
            }
            calls += usize::from(mouth < 0.5 && cat.mouth >= 0.5);
        }
        let expected = if button == 0 { ([1, 0], 0) } else { ([0, 0], 1) };
        assert_eq!((reaches, calls), expected);
    }
}

#[test]
fn genuine_double_clicks_keep_both_contacts() {
    for sequence in [[0, 0], [1, 1], [0, 1], [1, 0]] {
        let mut cat = Cat::new(Vec2::ZERO);
        let mut paws = Vec::new();
        for frame in 0..90 {
            let before = cat.impact;
            let mut input = Input::default();
            if frame == 0 || frame == 6 {
                input.buttons[sequence[frame / 6]] = true;
            }
            cat.update(1.0 / 60.0, input);
            if before < 0.45 && cat.impact > 0.45 {
                paws.push(usize::from(cat.tap[1] > cat.tap[0]));
            }
        }
        assert_eq!(paws, sequence);
    }
}

#[test]
fn fast_sweeps_and_reversals_keep_the_pointer_within_reach() {
    for hz in [30, 60, 120, 144] {
        let dt = 1.0 / hz as f32;
        for speed in [1200., 3600., 6000., 9600., 18000.] {
            for axis in [Vec2::X, Vec2::Y, Vec2::new(0.8, -0.6)] {
                for drag in [false, true] {
                    let mut cat = Cat::new(Vec2::ZERO);
                    let mut input = Input::default();
                    input.buttons[0] = drag;
                    cat.update(dt, input);
                    for i in 0..hz {
                        input.pointer += axis * (speed * dt * if i < hz / 2 { 1. } else { -1. });
                        cat.update(dt, input);
                        let gap = input.pointer.distance(cat.screen());
                        // An isolated jump can begin a dash, but a second moving sample
                        // must pick up the chase, even at low refresh rates.
                        if i > 0 {
                            assert!(gap < 53., "{hz} Hz, {speed}/s, {axis}, drag={drag}, frame {i}: {gap}");
                        }
                    }
                    for _ in 0..(hz + 14) / 15 {
                        cat.update(dt, input);
                    }
                    assert!(cat.screen().distance(input.pointer) < 39.);
                }
            }
        }
    }
}

#[test]
fn chasing_resumes_when_a_jump_turns_into_a_sweep() {
    let mut cat = Cat::new(Vec2::ZERO);
    cat.update(1. / 60., Input::at(Vec2::X * 900.));
    for i in 1..=12 {
        let point = Vec2::X * (900. + i as f32 * 160.);
        cat.update(1. / 60., Input::at(point));
        assert!(point.distance(cat.screen()) < 53.);
    }
}

#[test]
fn a_shake_does_not_strand_the_pet_across_the_screen() {
    use cat_cursor::signals::Shake;
    for shake in [Shake::Gentle, Shake::Hard] {
        let mut cat = Cat::new(Vec2::ZERO);
        cat.update(1. / 60., Input { shake: Some(shake), ..Default::default() });
        for i in 1..=20 {
            let point = Vec2::X * (i as f32 * 60.);
            cat.update(1. / 60., Input::at(point));
            assert!(cat.screen().distance(point) < 100.);
        }
        assert!(cat.dizzy.max(cat.purr) > 0.1);
    }
}

#[test]
fn a_fast_drag_respects_the_pets_own_follow_distance() {
    use cat_cursor::pet::Manner;
    for reach in [24.0, 64.0] {
        let mut manner = Manner::default();
        manner.motion.follow_distance = reach;
        let mut cat = Cat::new(Vec2::ZERO);
        cat.set_manner(manner.into());
        let dt = 1. / 60.;
        let mut input = Input { buttons: [true, false, false], ..Default::default() };
        cat.update(dt, input);
        input.pointer.x = 850.;
        cat.update(dt, input);
        let gap = input.pointer.x - cat.screen().x;
        assert!((reach..=reach + 16.).contains(&gap), "{gap} at {reach}");
        for _ in 0..12 {
            cat.update(dt, input);
        }
        assert!((input.pointer.x - cat.screen().x - reach).abs() < 0.5);
    }
}
