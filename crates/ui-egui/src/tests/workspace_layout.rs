//! The palette and view controls at the edges of the workspace, driven through the real tab strip.

use super::*;
use egui::{Rect, Shape};

fn screenshot(h: &mut Harness<BimApp>, name: &str) {
    if let Ok(folder) = std::env::var("BIMCRAFT_WORKSPACE_UI_DUMP") {
        h.render().unwrap().save(std::path::Path::new(&folder).join(name)).unwrap();
    }
}

#[test]
fn the_long_russian_browser_title_leaves_room_for_the_header_buttons() {
    let mut h = app(BOX);
    let name = "Архитектура комплекса — рабочая модель всех корпусов и пристроек";
    h.state_mut().lang = crate::lang::Lang::Russian;
    h.state_mut().compact = false;
    h.state_mut().run("project_info", json!({ "name": name }));
    h.set_size(vec2(900.0, 560.0));
    h.run();
    h.run();
    let browser = crate::lang::translated_in(crate::lang::Lang::Russian, "Project Browser").unwrap();
    let title = format!("{browser} · {name}");
    h.get_by_label(&title);
    let header = h.state().drop_headers.iter().find(|(p, _, _)| *p == crate::dock::Palette::Browser).unwrap().1;
    let dock_label = crate::lang::tf("Dock {}", &[browser]);
    let close_label = crate::lang::tf("Close {}", &[browser]);
    let dock_button = h.get_by_label(&dock_label).rect();
    let close_button = h.get_by_label(&close_label).rect();
    assert!(header.contains_rect(dock_button) && header.contains_rect(close_button));
    fn find(shape: &Shape, title: &str, elided: bool) -> Option<Rect> {
        match shape {
            Shape::Text(text) if text.galley.text() == title && text.galley.elided == elided => Some(text.visual_bounding_rect()),
            Shape::Vec(shapes) => shapes.iter().find_map(|shape| find(shape, title, elided)),
            _ => None,
        }
    }
    let text = h.output().shapes.iter().find_map(|shape| find(&shape.shape, &title, true)).expect("the title was shortened");
    assert!(text.left() >= header.left() && text.right() < dock_button.left(), "{text:?} encroaches on {dock_button:?}");
    h.hover_at(pos2(header.left() + 20.0, header.center().y));
    for _ in 0..5 {
        h.run();
    }
    assert!(h.output().shapes.iter().any(|shape| find(&shape.shape, &title, false).is_some()), "the tooltip shows the full title");
    screenshot(&mut h, "browser-title.png");
}

#[test]
fn the_browser_splitter_resizes_long_nested_russian_rows() {
    let mut h = app(BOX);
    h.set_size(vec2(1280.0, 1020.0));
    h.state_mut().lang = crate::lang::Lang::Russian;
    h.state_mut().compact = false;
    let folder = "Строение 2 · Архитектурные планы всех этажей";
    let view = "Строение 2 · Этаж 3 · Правое крыло и центр";
    let id = h.state_mut().run("duplicate_view", json!({"view": 100000, "name": view})).unwrap()["id"].as_u64().unwrap() as Id;
    h.state_mut().run("browser_organization", json!({"mode": "folders"})).unwrap();
    let created = h.state_mut().run("browser_folder", json!({"tree":"views", "name":folder, "in":"Floor Plans"})).unwrap();
    h.state_mut().run("browser_move", json!({"tree":"views", "views":[id], "to":created["folder"]})).unwrap();
    h.state_mut().browser_find = "Правое крыло".to_string();
    h.run();
    h.run();

    let original = panel_rect(&h, "left");
    // The hit strip spans both sides of the edge. Press on its dock side so the canvas does not get the press first.
    let splitter = |rect: Rect| pos2(rect.right() - 2.0, rect.bottom() - 45.0);
    h.hover_at(splitter(original));
    h.run();
    assert_eq!(h.output().platform_output.cursor_icon, egui::CursorIcon::ResizeHorizontal, "the splitter owns the pointer");
    drag_screen(&mut h, splitter(original), splitter(original) - vec2(135.0, 0.0), PointerButton::Primary);
    h.run_steps(3);
    let narrow = panel_rect(&h, "left");
    assert!(narrow.width() <= 175.0, "splitter moved from {original:?} to {narrow:?}");
    let group = h.get_by_label(folder).rect();
    let rows: Vec<_> = h.get_all_by_label(view).map(|node| node.rect()).collect();
    let row = rows.iter().copied().filter(|rect| narrow.contains_rect(*rect)).max_by(|a, b| a.left().total_cmp(&b.left()));
    screenshot(&mut h, "browser-rows-narrow.png");
    let row = row.unwrap_or_else(|| panic!("none of the matching rows {rows:?} are within {narrow:?}"));
    assert!(narrow.contains_rect(group), "folder {group:?} must fit in {narrow:?}");
    fn text_matches(shape: &Shape, full: &str, elided: bool) -> bool {
        match shape {
            Shape::Text(text) => text.galley.text() == full && text.galley.elided == elided,
            Shape::Vec(shapes) => shapes.iter().any(|shape| text_matches(shape, full, elided)),
            _ => false,
        }
    }
    let shows = |h: &Harness<BimApp>, full: &str, elided| h.output().shapes.iter().any(|shape| text_matches(&shape.shape, full, elided));
    assert!(shows(&h, view, true) && shows(&h, folder, true), "the row and its folder are shortened");
    h.hover_at(row.center());
    h.run_steps(5);
    assert!(shows(&h, view, false), "the tooltip contains the full name");
    screenshot(&mut h, "browser-rows-tooltip.png");
    click_at(&mut h, row.center());
    assert_eq!(h.state().browser_sel, [crate::browser::BrowserSel::View(crate::browser::Pick::View(Sheet::Plan(id)))]);
    let memory = h.ctx.memory(Clone::clone);
    let mut restored = app(BOX);
    restored.ctx.memory_mut(|old| *old = memory);
    restored.run_steps(3);
    assert!((panel_rect(&restored, "left").width() - narrow.width()).abs() < 4.0, "the persisted width restores");
    drag_screen(&mut h, splitter(narrow), splitter(narrow) + vec2(245.0, 0.0), PointerButton::Primary);
    h.run_steps(3);
    screenshot(&mut h, "browser-rows-wide.png");
    assert!(panel_rect(&h, "left").width() >= 380.0 && shows(&h, view, false), "the full row returns after widening");
}

fn open_tabs(h: &mut Harness<BimApp>, count: usize) -> Vec<Sheet> {
    let mut sheets = vec![Sheet::Plan(100000)];
    for i in 1..count {
        let view = h.state_mut().run("duplicate_view", json!({ "view": 100000, "name": format!("Wing view {i}") })).unwrap();
        let sheet = Sheet::Plan(view["id"].as_u64().unwrap() as Id);
        h.state_mut().open_sheet(sheet);
        sheets.push(sheet);
    }
    h.run();
    sheets
}

fn mouse_tab(h: &mut Harness<BimApp>, sheet: Sheet, button: PointerButton) {
    let rect = h.state().tab_rects.iter().find(|(view, _)| *view == sheet).expect("the tab is visible").1;
    let pos = pos2(rect.left() + 18.0, rect.center().y);
    if button == PointerButton::Secondary {
        right_click_at(h, pos);
        return;
    }
    h.hover_at(pos);
    h.run();
    for pressed in [true, false] {
        h.event(Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE });
    }
    h.run();
}

#[test]
fn middle_click_closes_active_and_inactive_tabs_through_the_close_flow() {
    let mut h = app(BOX);
    let sheets = open_tabs(&mut h, 3);
    mouse_tab(&mut h, sheets[1], PointerButton::Middle);
    assert_eq!(h.state().views, [sheets[0], sheets[2]]);
    assert_eq!(h.state().sheet, sheets[2]);
    mouse_tab(&mut h, sheets[2], PointerButton::Middle);
    assert_eq!(h.state().sheet, sheets[0]);
    assert_eq!(h.state().views, [sheets[0]]);
    h.state_mut().run("wall", json!({ "points": [[0, 0], [0, -4000]] }));
    h.run();
    mouse_tab(&mut h, sheets[0], PointerButton::Middle);
    assert!(matches!(h.state().pending, Some(crate::Pending::CloseProject(_))));
    press(&mut h, "Cancel");
    assert!(h.state().dirty());
}

#[test]
fn view_tab_context_menu_closes_by_row_position_including_overflow() {
    for (action, expected) in
        [("Close Other Tabs", vec![1]), ("Close Tabs to the Left", vec![1, 2, 3, 4, 5, 6, 7]), ("Close Tabs to the Right", vec![0, 1])]
    {
        let mut h = app(BOX);
        h.set_size(vec2(900.0, 620.0));
        h.state_mut().tab_groups = true;
        let sheets = open_tabs(&mut h, 8);
        assert!(h.state().tab_rects.len() < sheets.len(), "some tabs overflow");
        let before = h.state().session.model.elements.iter().count();
        mouse_tab(&mut h, sheets[1], PointerButton::Secondary);
        if action == "Close Other Tabs" {
            screenshot(&mut h, "tab-context-menu.png");
        }
        press(&mut h, action);
        let expected: Vec<_> = expected.into_iter().map(|i| sheets[i]).collect();
        assert_eq!(h.state().views, expected);
        assert_eq!(h.state().sheet, if expected.contains(&sheets[7]) { sheets[7] } else { sheets[1] });
        assert_eq!(h.state().session.model.elements.iter().count(), before);
        mouse_tab(&mut h, expected[0], PointerButton::Secondary);
        assert!(h.get_by_label("Close Tabs to the Left").accesskit_node().is_disabled());
    }
}

#[test]
fn view_tab_context_menu_preserves_other_projects_and_their_floating_views() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Second.bimc");
    let mut project = Session::new();
    project.script(BOX).unwrap();
    project.execute("save", &json!({"path": path})).unwrap();

    let mut h = app(BOX);
    let first = h.state().project_seq;
    let sheets = open_tabs(&mut h, 3);
    h.state_mut().float_view(sheets[2], pos2(480.0, 330.0));
    assert!(h.state_mut().open_path(&path));
    h.run();
    let keep = h.state().sheet;
    let tab = h.state().tab_rects.last().expect("the second project's tab").1;
    right_click_at(&mut h, pos2(tab.left() + 18.0, tab.center().y));
    press(&mut h, "Close Other Tabs");
    assert_eq!(h.state().project_count(), 2);
    assert_eq!(h.state().sheet, keep);
    let behind = h.state().projects.iter().find(|p| p.uid == first).unwrap();
    assert!(behind.session.dirty(), "its unsaved changes are still there");
    assert_eq!(behind.views, [sheets[1]]);
    assert!(behind.floating.iter().any(|view| view.sheet == sheets[2]));
}

#[test]
fn the_zoom_buttons_keep_below_the_view_tabs_when_the_pane_resizes() {
    let mut h = app(BOX);
    h.state_mut().compact = false;
    let sheets = open_tabs(&mut h, 9);
    for width in [1280.0, 900.0, 1150.0] {
        h.set_size(vec2(width, 620.0));
        h.state_mut().open_sheet(sheets[0]);
        h.run();
        let bar = h.state().tab_bar;
        let view = h.state().view_rect;
        for label in ["Zoom to Fit", "Zoom In", "Zoom Out"] {
            let button = h.get_by_label(label).rect();
            assert!(view.contains_rect(button) && button.top() >= bar.bottom() + 5.0, "{label} at {button:?}, tabs at {bar:?}");
        }
        if width == 900.0 {
            screenshot(&mut h, "zoom-below-tabs.png");
        }
    }
}

#[test]
fn workspace_layout_screenshots_in_each_look() {
    use crate::style::Profile;
    use egui::ThemePreference;

    if std::env::var_os("BIMCRAFT_WORKSPACE_UI_DUMP").is_none() {
        return;
    }
    for (profile, profile_name) in [(Profile::BimCraft, "bimcraft"), (Profile::Rev, "rev")] {
        let mut h = harness(BOX, 0.25, profile);
        h.state_mut().lang = crate::lang::Lang::Russian;
        h.state_mut().compact = false;
        h.state_mut().run("project_info", json!({ "name": "Архитектура комплекса — рабочая модель корпусов и пристроек" }));
        h.set_size(vec2(900.0, 620.0));
        let sheets = open_tabs(&mut h, 9);
        h.state_mut().open_sheet(sheets[0]);
        for (theme, light_canvas, look) in [
            (ThemePreference::Light, false, "light"),
            (ThemePreference::Dark, false, "dark"),
            (ThemePreference::Dark, true, "dark-ui-light-canvas"),
        ] {
            h.ctx.set_theme(theme);
            h.state_mut().light_canvas = light_canvas;
            h.run();
            h.run();
            screenshot(&mut h, &format!("{profile_name}-{look}.png"));
        }
    }
}
