use super::*;
use egui::MouseWheelSource;

fn scroll(h: &mut Harness<BimApp>, delta: egui::Vec2, source: MouseWheelSource, modifiers: Modifiers) {
    let unit = if source == MouseWheelSource::Wheel { MouseWheelUnit::Line } else { MouseWheelUnit::Point };
    for phase in [TouchPhase::Start, TouchPhase::Move, TouchPhase::End] {
        if source != MouseWheelSource::Wheel || phase == TouchPhase::Move {
            let delta = if phase == TouchPhase::Move { delta } else { egui::Vec2::ZERO };
            h.event(Event::MouseWheel { unit, delta, phase, modifiers, source });
            h.run();
        }
    }
}

#[test]
fn trackpad_pans_a_plan_without_finishing_its_wall_chain() {
    let mut h = app(BOX);
    let start = P2(3000.0, 2500.0);
    let end = P2(7000.0, 2500.0);
    shortcut(&mut h, "WA");
    click(&mut h, start);
    let Tool::Wall(points) = &h.state().tool else { panic!("wall tool") };
    let points = points.clone();
    assert_eq!(points.len(), 1);
    let model = Arc::clone(&h.state().session.model);
    let at = h.state().screen(start);
    let span = h.state().screen(end) - at;
    h.hover_at(at);
    h.run();
    for modifiers in [Modifiers::NONE, Modifiers::SHIFT] {
        let before = h.state().screen(start);
        let offset = vec2(35.0, 24.0);
        scroll(&mut h, offset, MouseWheelSource::Trackpad, modifiers);
        let after = h.state().screen(start);
        assert!((after - before - offset).length() < 0.1, "the plan follows both axes");
        assert!((h.state().screen(end) - after - span).length() < 0.1, "the scale stays put");
    }
    assert!(Arc::ptr_eq(&model, &h.state().session.model));
    assert!(matches!(&h.state().tool, Tool::Wall(current) if *current == points));
    assert!(h.state().selection.is_empty());
    let count = walls(&h).len();
    click(&mut h, end);
    assert_eq!(walls(&h).len(), count + 1, "the next click finishes the same wall");
}

#[test]
fn mac_trackpad_pinch_and_mouse_wheel_still_zoom_the_plan() {
    let mut h = app(BOX);
    let (a, b) = (P2(4000.0, 2500.0), P2(7000.0, 2500.0));
    let at = h.state().screen(a);
    let initial = (h.state().screen(b) - at).length();
    h.hover_at(at);
    h.run();
    h.event(Event::Zoom(1.25));
    h.run();
    let pinched = (h.state().screen(b) - h.state().screen(a)).length();
    assert!(pinched > 1.2 * initial && (h.state().screen(a) - at).length() < 0.1);
    scroll(&mut h, vec2(0.0, 2.0), MouseWheelSource::Wheel, Modifiers::NONE);
    assert!((h.state().screen(b) - h.state().screen(a)).length() > pinched);
}

#[test]
fn trackpad_pans_and_with_shift_orbits_3d_at_the_same_scale() {
    let mut h = app(BOX);
    press(&mut h, "Default 3D View");
    let cam = |h: &Harness<BimApp>| h.state().orbit.camera.unwrap();
    let start = cam(&h);
    let at = h.state().orbit.rect.center();
    h.hover_at(at);
    h.run();
    let point = start.target;
    let offset = vec2(35.0, 24.0);
    scroll(&mut h, offset, MouseWheelSource::Trackpad, Modifiers::NONE);
    let panned = cam(&h);
    let (old, new) = (start.project(point), panned.project(point));
    let ppp = f64::from(h.state().orbit.ppp);
    assert!((new.0 - old.0 - f64::from(offset.x) * ppp).abs() < 0.5);
    assert!((new.1 - old.1 - f64::from(offset.y) * ppp).abs() < 0.5);
    assert_eq!((panned.azimuth, panned.elevation, panned.scale), (start.azimuth, start.elevation, start.scale));
    scroll(&mut h, offset, MouseWheelSource::Trackpad, Modifiers::SHIFT);
    let orbited = cam(&h);
    assert!((orbited.azimuth - panned.azimuth).abs() > 5.0);
    assert!((orbited.elevation - panned.elevation).abs() > 5.0);
    assert_eq!(orbited.scale, panned.scale);
    assert!(h.state().selection.is_empty());
    scroll(&mut h, offset, MouseWheelSource::Momentum, Modifiers::NONE);
    assert_eq!(cam(&h), orbited, "an orbit does not coast as a pan");
    scroll(&mut h, vec2(8.0, 4.0), MouseWheelSource::Trackpad, Modifiers::NONE);
    let before_momentum = cam(&h);
    scroll(&mut h, offset, MouseWheelSource::Momentum, Modifiers::NONE);
    let coasting = cam(&h);
    assert_ne!(coasting.target, before_momentum.target);
    assert_eq!(coasting.scale, before_momentum.scale);
    h.event(Event::Zoom(1.2));
    h.run();
    let pinched = cam(&h);
    assert!(pinched.scale > coasting.scale);
    scroll(&mut h, vec2(0.0, 2.0), MouseWheelSource::Wheel, Modifiers::NONE);
    assert!(cam(&h).scale > pinched.scale, "a wheel still zooms in 3D");
}

#[test]
fn shift_trackpad_orbit_keeps_the_selected_wall_in_place() {
    let mut h = app(BOX);
    press(&mut h, "Default 3D View");
    let wall = *h.state().session.model.elements.iter().find(|(_, element)| element.category() == "wall").unwrap().0;
    let scene = bimcraft_core::view3d::Scene::new(&h.state().session.model);
    let (lo, hi) = scene.extent_of(&[wall]).unwrap();
    let middle = std::array::from_fn(|i| (lo[i] + hi[i]) / 2.0);
    let at = h.state().orbit.rect.center();
    h.hover_at(at);
    h.state_mut().selection = vec![wall];
    h.run();

    let before = h.state().screen3(middle);
    let camera = h.state().orbit.camera.unwrap();
    assert!((before - at).length() > 15.0, "the wall is away from the original orbit centre");
    scroll(&mut h, vec2(45.0, 14.0), MouseWheelSource::Trackpad, Modifiers::SHIFT);
    let after = h.state().orbit.camera.unwrap();
    assert!((after.azimuth - camera.azimuth).abs() > 10.0);
    assert_eq!(after.scale, camera.scale);
    assert!((h.state().screen3(middle) - before).length() < 1.0, "the selected wall stays on the same pixel");
    assert_eq!(h.state().selection, vec![wall]);

    h.state_mut().selection.clear();
    h.run();
    scroll(&mut h, vec2(45.0, 14.0), MouseWheelSource::Trackpad, Modifiers::SHIFT);
    assert_eq!(h.state().orbit.camera.unwrap().target, after.target, "an empty selection turns about the current target");
}

#[test]
fn trackpad_does_not_change_the_active_view_during_a_wall_chain() {
    let mut h = app(BOX);
    let plan = h.state().sheet;
    h.state_mut().open_sheet(Sheet::View3D);
    h.state_mut().float_view(Sheet::View3D, pos2(430.0, 230.0));
    h.state_mut().open_sheet(plan);
    h.state_mut().tool = Tool::Wall(vec![P2(3000.0, 2500.0)]);
    h.run();
    let float = &h.state().floating[0];
    let at = float.at + float.size * 0.45;
    h.hover_at(at);
    h.run();
    scroll(&mut h, vec2(30.0, 12.0), MouseWheelSource::Trackpad, Modifiers::NONE);
    assert_eq!(h.state().sheet, plan);
    assert!(matches!(&h.state().tool, Tool::Wall(points) if points == &[P2(3000.0, 2500.0)]));
    h.state_mut().tool = Tool::Modify;
    h.run();
    scroll(&mut h, vec2(30.0, 12.0), MouseWheelSource::Trackpad, Modifiers::NONE);
    assert_eq!(h.state().sheet, Sheet::View3D, "the same gesture can activate the view after drawing");
}

#[test]
fn trackpad_pans_a_family_plan_without_zooming() {
    let family = r#"family {"name":"Box","category":"generic","types":{"T":{}},"forms":[{"profile":[[0,0],[400,0],[400,300],[0,300]],"from":0,"to":600}]}"#;
    let mut h = app(&format!("{BOX}\n{family}"));
    h.set_size(vec2(1600.0, 1100.0));
    h.state_mut().edit_family("Box");
    h.run();
    super::family_views::view(&mut h, Some(bimcraft_core::family::views::Which::Plan));
    let point = |h: &Harness<BimApp>, q| h.state().active_family().unwrap().views.screen_of(q).unwrap();
    let (a, b) = ([0.0, 0.0, 0.0], [400.0, 300.0, 0.0]);
    let (before, other) = (point(&h, a), point(&h, b));
    let at = h.state().view_rect.center();
    h.hover_at(at);
    h.run();
    let delta = vec2(30.0, 18.0);
    scroll(&mut h, delta, MouseWheelSource::Trackpad, Modifiers::NONE);
    assert!((point(&h, a) - before - delta).length() < 1.0);
    assert!((point(&h, b) - other - delta).length() < 1.0);
}
