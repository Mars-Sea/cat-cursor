use cat_cursor::pet::Pet;
#[cfg(feature = "desktop")]
use cat_cursor::preview::simulate;
fn rig(extra: &str) -> Pet {
    Pet::from_toml(
        "test",
        &format!("format=1\nname='T'\n[colors]\nfur='#ffffff'\nline='#111111'\neye='#ffffff'\nlid='#111111'\n{extra}"),
    )
    .unwrap()
}
#[cfg(feature = "desktop")]
#[test]
fn predicts_missed_idle_and_exercises_real_schedule() {
    let p = rig("[[actions]]\non='sitting'\nseconds=1\nevery=[8,20]\nsay='HI'");
    assert!(p.manner.warnings()[0].contains("unreachable"));
    assert!(!simulate(&p, "idle").unwrap().contains("sitting"));
    for name in ["rabbit", "shiba", "lihua-classic", "lihua-silver", "lihua-socks"] {
        let p = Pet::open(std::path::Path::new("examples/pets").join(name).as_path()).unwrap();
        assert!(p.manner.warnings().is_empty(), "{name}");
        let log = simulate(&p, "idle").unwrap();
        assert!(log.contains("sitting"), "{name}: {log}");
    }
}

use cat_cursor::{
    cat::{Cat, Input},
    pet::Trigger,
};
use glam::Vec2;
fn actor(extra: &str) -> Cat {
    let mut c = Cat::new(Vec2::ZERO);
    c.set_manner(rig(extra).manner);
    c
}
#[test]
fn responses_do_not_change_input_or_rest() {
    let mut c = actor(
        "[responses]\nleft_click='disable'\nscroll_up='disable'\n[[actions]]\non='double_click'\nseconds=1\nsay='TWO'",
    );
    let click = Input { buttons: [true, false, false], ..Default::default() };
    c.update(0.05, click);
    c.update(0.1, Input::default());
    c.update(0.05, click);
    assert_eq!(c.tap, [0.; 2]);
    assert_eq!(c.says().unwrap().0, "TWO");
    c.update(0.05, Input { scroll: -20., ..Default::default() });
    assert_eq!(c.ball, 0.);
    c.update(0.05, Input { scroll: 20., ..Default::default() });
    assert!(c.ball > 0.);
    c.go_to_nest(Vec2::ZERO);
    for _ in 0..60 {
        c.update(0.05, click);
    }
    assert!(c.is_settled_in_nest());
    assert!(c.says().is_none());
}
#[test]
fn edges_and_sustained_drag_are_distinct() {
    let mut c = actor("[[actions]]\non='drag'\nseconds=0.3\nsay='GO'");
    let mut input = Input { buttons: [true, false, false], ..Default::default() };
    c.update(0.1, input);
    input.pointer.x = 20.;
    c.update(0.05, input);
    assert!(c.fired(Trigger::DragStart));
    assert_eq!(c.stretch, 0.);
    for _ in 0..10 {
        c.update(0.05, input);
    }
    assert!(!c.fired(Trigger::DragStart));
    assert_eq!(c.says().unwrap().0, "GO");
    c.update(0.05, Input::default());
    assert!(c.fired(Trigger::DragEnd));
    assert!(c.says().is_none());
}
#[test]
fn optional_motion_controls_preserve_legacy_defaults() {
    let mut old = actor("");
    let mut explicit = actor("[idle]\nbreathing=1\n[motion]\nturn_speed=1\nfollow_distance=36");
    let mut quiet = actor(
        "[idle]\nbreathing=0\nblinking=false\near_twitch=0\nlook_at_cursor=false\nsway=0\ntail_sway=0\n[motion]\nfollow_distance=60",
    );
    for i in 0..310 {
        let input = Input::at(Vec2::new(i.min(60) as f32 * 3., 0.));
        for c in [&mut old, &mut explicit, &mut quiet] {
            c.update(1. / 60., input);
        }
        assert_eq!(old.pose, explicit.pose);
        assert_eq!(quiet.blink, 0.);
    }
    assert_ne!(old.pose, quiet.pose);
    assert!((quiet.at - old.at).length() > 12.);
}
fn right(c: &mut Cat) -> Option<usize> {
    c.update(0.03, Input { buttons: [false, true, false], ..Default::default() });
    let n = c.action_index();
    c.update(0.23, Input::default());
    n
}
#[test]
fn history_priority_cooldown_and_no_repeat() {
    let mut c = actor(
        "[[actions]]\non='right_click'\nsay='A'\nseconds=0.2\navoid_repeat=true\nweight=2\n[[actions]]\non='right_click'\nsay='B'\nseconds=0.2\navoid_repeat=true\n[[actions]]\non='right_click'\nsay='C'\nseconds=0.2\nwhen={recent_count_min=3,within=2}\npriority=2\ncooldown=1",
    );
    assert_ne!(right(&mut c), right(&mut c));
    assert_eq!(right(&mut c), Some(2));
    assert_ne!(right(&mut c), Some(2));
}
#[test]
fn chain_plays_in_order_and_hot_reload_clears_state() {
    let mut c = actor(
        "[[actions]]\non='right_click'\nthen='second'\nsay='A'\nseconds=0.2\n[[actions]]\non='right_click'\nid='second'\nhold=[0.2,0.7]\nsay='B'\nseconds=0.5",
    );
    assert_eq!(right(&mut c), Some(0));
    assert_eq!(c.action_index(), Some(1));
    c.set_manner(rig("").manner);
    assert!(c.action_index().is_none());
    assert!(c.says().is_none());
}
#[test]
fn floating_wing_and_wink_change_the_rendered_geometry() {
    let p = rig(
        "[habits]\ngait='float'\n[[parts]]\nid='wing'\non='front_left'\nfrom=[0,0,0]\nto=[18,0,0]\nradius=4\n[[actions]]\non='right_click'\nseconds=1\n[actions.tracks]\neye_open_left=[[0,0],[0.5,-1],[1,0]]\n[actions.parts.wing]\nscale=[[0,0],[0.5,-1],[1,0]]",
    );
    let mut c = Cat::new(Vec2::ZERO);
    c.set_manner(p.manner.clone());
    for _ in 0..3 {
        c.update(0.2, Input::default());
    }
    let count = || p.figure(&c, &Default::default()).prims.len();
    let before = count();
    assert!(c.pose.paws[0].y > 6.);
    c.perform(0);
    c.update(0.25, Input::default());
    c.update(0.25, Input::default());
    assert_eq!(p.figure(&c, &Default::default()).prims.len() + 1, before);
    assert!(c.pose.eye_delta[0] < -0.75 && c.pose.eye_delta[1] == 0.);
}

#[test]
fn feedback_draws_effects_and_optional_drag_props_without_leaking() {
    let mut counts = Vec::new();
    for prop in ["off", "yarn", "bone", "letter", "book", "orb"] {
        let p = rig(&format!("[feedback]\nprop='{prop}'\nhearts=false\n[feedback.effects]\ndrag='spark'"));
        let mut c = Cat::new(Vec2::ZERO);
        c.set_manner(p.manner.clone());
        c.yarn_enabled = true;
        let mut input = Input { buttons: [true, false, false], ..Default::default() };
        c.update(0.02, input);
        input.pointer.x = 40.;
        c.update(0.12, input);
        assert!(c.fired(Trigger::Drag));
        let figure = p.figure(&c, &Default::default());
        assert!(!figure.overflowed);
        counts.push(figure.strokes.len());
        c.update(0.1, input);
        assert!(!c.fired(Trigger::Drag));
        assert_eq!(c.yarn.is_some(), prop != "off");
        c.set_manner(rig("").manner);
        assert!(c.yarn.is_none() && !c.fired(Trigger::Drag));
    }
    assert!(counts[1..].iter().all(|&n| n > counts[0]), "{counts:?}");
}

#[cfg(feature = "desktop")]
#[test]
fn traces_show_real_edges_before_delayed_poses_and_no_false_nest_sleep() {
    let p = rig(
        "[[actions]]\non='left_click'\nseconds=0.5\nsay='A'\n[[actions]]\non='left_click'\nseconds=0.3\npriority=2\nwhen={recent_count_min=3,within=0.3}\nsay='B'",
    );
    let trace = simulate(&p, "rapid-click").unwrap();
    assert_eq!(trace.matches("event left_click").count(), 3, "{trace}");
    assert!(trace.contains("0.70s event left_click") && trace.contains("#2 left_click"), "{trace}");
    let nest = simulate(&p, "nest").unwrap();
    for name in ["nest_start", "nest_arrive", "in_nest", "nest_leave", "wake"] {
        assert_eq!(nest.matches(&format!("event {name}")).count(), 1, "{nest}");
    }
    assert!(!nest.contains("event fall_asleep"), "{nest}");
}

#[test]
fn overlay_survives_concurrent_events_and_stops_on_reload() {
    let mut c = actor(
        "[responses]\nleft_click='overlay'\n[[actions]]\non='left_click'\nseconds=1\nsay='HI'\n[[actions]]\non='loading_start'\nseconds=1\neffect='notes'",
    );
    c.update(0.13, Input { buttons: [true, false, false], loading: true, ..Default::default() });
    assert_eq!(c.layer_indices().count(), 2);
    assert!(c.tap[0] > 0. && c.says().is_some());
    c.set_manner(rig("").manner);
    assert_eq!(c.layer_indices().count(), 0);
    assert_eq!(c.tap, [0.; 2]);
    assert!(c.says().is_none());
}

#[test]
fn invalid_behavior_is_rejected_before_playback() {
    let base = "format=1\nname='T'\n[colors]\nfur='#ffffff'\nline='#111111'\neye='#ffffff'\nlid='#111111'\n";
    for invalid in [
        "[motion]\nfollow_distance=0",
        "[idle]\nblink_interval=[2,1]",
        "[responses]\nleft_click='replace'",
        "[[actions]]\non='shake'\nseconds=1\nsay='A'\nid='a'\nthen='a'",
        "[[actions]]\non='shake'\nseconds=1\nsay='A'\nwhen={recent_count_min=0,within=2}",
        "[[actions]]\non='shake'\nseconds=1\nsay='A'\nhold=[0.8,0.2]",
        "[[actions]]\non='shake'\nseconds=1\n[actions.parts.missing]\nscale=[[0,0],[1,0]]",
        "[feedback.sounds]\nmeow='arbitrary.wav'",
    ] {
        assert!(Pet::from_toml("invalid", &format!("{base}{invalid}")).is_err(), "{invalid}");
    }
}

#[cfg(feature = "desktop")]
#[test]
fn interaction_trace_exercises_input_edges() {
    let log = simulate(&rig(""), "interactions").unwrap();
    for event in [
        "right_click",
        "middle_click",
        "long_press",
        "release",
        "scroll_up",
        "scroll_down",
        "loading_start",
        "loading",
        "loading_end",
        "volume_up",
        "volume_down",
        "mute",
        "unmute",
        "sharp_turn",
        "sudden_stop",
        "shake",
        "hard_shake",
    ] {
        let label = format!("event {event}");
        assert_eq!(log.lines().filter(|line| line.ends_with(&label)).count(), 1, "{event} in {log}");
    }
}
