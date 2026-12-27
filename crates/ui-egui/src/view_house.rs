//! The 3D orientation cube, shared by project, family and adaptive views. The six face normals define 26 camera
//! directions with the edge strips and corners. Labels and highlights follow the same projection as picking.
//! Home, orbit drag, camera glide and the orientation menu use the existing navigation actions.

use bimcraft_core::model::Id;
use bimcraft_core::orient::Kind;
use bimcraft_core::view3d::{Camera, P3, STEEPEST};
use bimcraft_i18n::msg;
use egui::epaint::{Mesh, Vertex};
use egui::{Color32, CursorIcon, Painter, Pos2, Rect, Sense, Stroke, TextureId, Ui, pos2, vec2};
use serde_json::{Value, json};

use crate::lang::t;
use crate::orbit::Orbit;
use crate::style::canvas_pal;

/// The side of the cube's square, in points, and how far it stands clear of what is right of it.
pub(crate) const SIZE: f32 = 90.0;
const GAP: f32 = 8.0;
/// How far a side's edge and corner zones reach in from its rim, as a part of half its width (the ViewCube's).
const BAND: f64 = 0.3;
/// The lettering of the sides' names, in points when the side faces the eye.
const LABEL: f32 = 10.5;
/// How long a click's turn glides, as a part of a second.
pub(crate) const GLIDE: f64 = 0.3;

/// A zone of the cube, by the direction it looks at the model from: -1, 0 or 1 along x, y and z. A side has one of them
/// set, an edge two (those of the two sides it joins), a corner three.
pub(crate) type Zone = [i8; 3];

/// The sides, as the ViewCube's faces: the direction each looks from (its outward normal), its name, and the camera's
/// azimuth and elevation that look at the model from that side.
pub(crate) const SIDES: [(Zone, &str, f64, f64); 6] = [
    ([0, 0, 1], msg!("TOP"), -90., STEEPEST),
    ([0, 0, -1], msg!("BOTTOM"), -90., -STEEPEST),
    ([0, -1, 0], msg!("FRONT"), -90., 0.),
    ([0, 1, 0], msg!("BACK"), 90., 0.),
    ([1, 0, 0], msg!("RIGHT"), 0., 0.),
    ([-1, 0, 0], msg!("LEFT"), 180., 0.),
];

/// The camera's azimuth and elevation that look at the model from `zone`: a side's as [`SIDES`] has them (the top's and the
/// bottom's straight down and up, facing north), an edge's and a corner's from between their sides (45° up
/// over an edge of the top, 35.26° over a corner).
pub(crate) fn look(zone: Zone) -> (f64, f64) {
    if let Some((.., az, el)) = SIDES.iter().find(|(n, ..)| *n == zone) {
        return (*az, *el);
    }
    let d = zone.map(f64::from);
    let flat = d[0].hypot(d[1]);
    (if flat > 0.0 { d[1].atan2(d[0]).to_degrees() } else { -90.0 }, d[2].atan2(flat).to_degrees())
}

/// The side the camera looks straight at, as a click on it left it (the top's and the bottom's from any azimuth): its name
/// stays lettered on it while the camera stays, pointer or not, as the ViewCube's does.
fn facing(cam: &Camera) -> Option<Zone> {
    let turn = |a: f64| (a + 540.0).rem_euclid(360.0) - 180.0;
    SIDES
        .iter()
        .find(|(_, _, az, el)| (cam.elevation - el).abs() < 1e-6 && (el.abs() > 45.0 || turn(cam.azimuth - az).abs() < 1e-6))
        .map(|s| s.0)
}

/// The cube's palette. Its Settings keys are the original house's colour keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colours {
    pub caps: [u8; 3],
    pub sides: [u8; 3],
    pub edges: [u8; 3],
    pub corners: [u8; 3],
}

impl Default for Colours {
    fn default() -> Self {
        Self { caps: [226, 233, 241], sides: [218, 225, 234], edges: [190, 201, 214], corners: [174, 187, 202] }
    }
}

impl Colours {
    pub(crate) fn to_json(self) -> Value {
        json!({"roof": self.caps, "walls": self.sides, "door": self.edges, "window": self.corners})
    }

    /// What [`to_json`](Self::to_json) wrote, over `base`: a colour missing or not three bytes keeps `base`'s.
    pub(crate) fn from_json(v: &Value, base: Colours) -> Colours {
        let get = |key: &str, or: [u8; 3]| serde_json::from_value::<[u8; 3]>(v[key].clone()).unwrap_or(or);
        let previous_default = Colours { caps: [96, 98, 104], sides: [238, 233, 222], edges: [168, 112, 62], corners: [150, 196, 226] };
        let read = Colours {
            caps: get("roof", base.caps),
            sides: get("walls", base.sides),
            edges: get("door", base.edges),
            corners: get("window", base.corners),
        };
        // Preserve custom palettes. Only the shipped house palette maps to the shipped cube palette.
        if read == previous_default { base } else { read }
    }
}

/// A face in local right/up coordinates. The same projection and band boundaries drive drawing and picking.
#[derive(Clone, Copy)]
struct Face {
    normal: Zone,
    name: &'static str,
    right: P3,
    up: P3,
}

impl Face {
    fn new(normal: Zone, name: &'static str) -> Self {
        let n = normal.map(f64::from);
        let right = if normal[2] == 0 { cross([0., 0., 1.], n) } else { [1., 0., 0.] };
        Self { normal, name, right, up: cross(n, right) }
    }

    fn point(self, x: f64, y: f64) -> P3 {
        add(self.normal.map(f64::from), add(scale(self.right, x), scale(self.up, y)))
    }

    fn quad(self, x: [f64; 2], y: [f64; 2], seen: &Seen) -> [Pos2; 4] {
        [self.point(x[0], y[0]), self.point(x[1], y[0]), self.point(x[1], y[1]), self.point(x[0], y[1])].map(|p| seen.at(p))
    }

    fn zone(self, x: i8, y: i8) -> Zone {
        std::array::from_fn(|axis| self.normal[axis] + self.right[axis] as i8 * x + self.up[axis] as i8 * y)
    }

    fn pick(self, seen: &Seen, at: Pos2) -> Option<Zone> {
        let d = at - seen.at(self.point(0., 0.));
        let x_axis = seen.vector(self.right);
        let y_axis = seen.vector(self.up);
        let det = x_axis.x * y_axis.y - x_axis.y * y_axis.x;
        if det.abs() < 1e-6 {
            return None;
        }
        let x = f64::from((d.x * y_axis.y - d.y * y_axis.x) / det);
        let y = f64::from((x_axis.x * d.y - x_axis.y * d.x) / det);
        let band = |v: f64| {
            if v < -INNER {
                -1
            } else if v > INNER {
                1
            } else {
                0
            }
        };
        (x.abs() <= 1.000_001 && y.abs() <= 1.000_001).then(|| self.zone(band(x), band(y)))
    }
}

const INNER: f64 = 1.0 - BAND;
const BANDS: [(i8, [f64; 2]); 3] = [(-1, [-1., -INNER]), (0, [-INNER, INNER]), (1, [INNER, 1.])];

fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: P3, k: f64) -> P3 {
    a.map(|v| v * k)
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// The camera axes and the orientation cube's screen projection, independent of the model camera's lens.
struct Seen {
    back: P3,
    right: P3,
    up: P3,
    centre: Pos2,
    scale: f64,
}

impl Seen {
    fn new(cam: &Camera, rect: Rect) -> Self {
        let (a, e) = (cam.azimuth.to_radians(), cam.elevation.clamp(-STEEPEST, STEEPEST).to_radians());
        let back = [e.cos() * a.cos(), e.cos() * a.sin(), e.sin()];
        let right = [-a.sin(), a.cos(), 0.0];
        let up = cross(back, right);
        // A radius of sqrt(3) bounds the projection at every angle and leaves room for Home.
        let scale = f64::from((rect.width().min(rect.height()) / 2.0 - 5.0).max(1.0)) / 3.0_f64.sqrt();
        Self { back, right, up, centre: rect.center(), scale }
    }

    fn vector(&self, p: P3) -> egui::Vec2 {
        vec2((dot(p, self.right) * self.scale) as f32, (-dot(p, self.up) * self.scale) as f32)
    }

    fn at(&self, p: P3) -> Pos2 {
        self.centre + self.vector(p)
    }

    fn visible(&self) -> impl Iterator<Item = Face> + '_ {
        SIDES.iter().filter(|(n, ..)| dot(n.map(f64::from), self.back) > 0.02).map(|(n, name, ..)| Face::new(*n, name))
    }
}

/// The visible faces of a convex cube share boundaries and have no overlapping interiors.
pub(crate) fn zone_at(cam: &Camera, rect: Rect, at: Pos2) -> Option<Zone> {
    let seen = Seen::new(cam, rect);
    seen.visible().find_map(|face| face.pick(&seen, at))
}

/// One interior point per visible face that shares the zone. Tests use these for both input and rendered color.
#[cfg(test)]
pub(crate) fn zone_points(cam: &Camera, rect: Rect, zone: Zone) -> Vec<Pos2> {
    let seen = Seen::new(cam, rect);
    let middle = |direction: P3| dot(zone.map(f64::from), direction) * (1.0 + INNER) / 2.0;
    seen.visible()
        .filter(|face| dot(zone.map(f64::from), face.normal.map(f64::from)) == 1.0)
        .map(|face| seen.at(face.point(middle(face.right), middle(face.up))))
        .collect()
}

#[cfg(test)]
pub(crate) fn sides_seen(cam: &Camera, rect: Rect) -> Vec<(Zone, &'static str)> {
    Seen::new(cam, rect).visible().map(|f| (f.normal, f.name)).collect()
}

/// Shade the neutral palette so the cube's depth reads on both light and dark canvases.
fn shade(c: Color32, n: P3) -> Color32 {
    let k = 0.85 + 0.1 * dot(n, [-0.35, -0.48, 0.8]);
    tone(c, k as f32)
}

/// `pts`, a convex outline, filled in `colour` as a plain mesh. Not as egui's polygon, whose anti-aliased rim runs out along
/// each corner's bisector by one over its sine: a side seen nearly edge on has corners so sharp that its rim shot out in long
/// spikes as the house turned. The edges are drawn as lines over it.
fn fill(p: &Painter, pts: &[Pos2], colour: Color32) {
    if pts.len() < 3 || pts.iter().any(|q| !q.is_finite()) {
        return;
    }
    let mut mesh = Mesh::default();
    for q in pts {
        mesh.colored_vertex(*q, colour);
    }
    for k in 1..pts.len() as u32 - 1 {
        mesh.add_triangle(0, k, k + 1);
    }
    p.add(egui::Shape::mesh(mesh));
}

/// The outline `pts`, each edge a line of its own (no joins to spike).
fn edges(p: &Painter, pts: &[Pos2], ink: Stroke) {
    for (k, a) in pts.iter().enumerate() {
        let b = pts[(k + 1) % pts.len()];
        if a.is_finite() && b.is_finite() {
            p.line_segment([*a, b], ink);
        }
    }
}

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// `c` lighter (`k` over 1) or darker.
fn tone(c: Color32, k: f32) -> Color32 {
    let f =
        |v: u8| if k >= 1.0 { (f32::from(v) + (255.0 - f32::from(v)) * (k - 1.0)).round() as u8 } else { (f32::from(v) * k).round() as u8 };
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}

/// Whether lettering on `c` reads in dark ink.
fn light(c: Color32) -> bool {
    0.299 * f32::from(c.r()) + 0.587 * f32::from(c.g()) + 0.114 * f32::from(c.b()) > 140.0
}

/// Draw the orientation cube, its direction labels and Home within the existing navigation overlay.
pub(crate) fn draw(p: &Painter, cam: &Camera, rect: Rect, hover: Option<Pos2>, colours: &Colours) {
    let seen = Seen::new(cam, rect);
    let cp = canvas_pal();
    let lit = hover.and_then(|at| zone_at(cam, rect, at));
    let active = facing(cam);
    let home = home_rect(rect);

    for face in seen.visible() {
        let normal = face.normal.map(f64::from);
        let centre = if face.normal[2] == 0 { colours.sides } else { colours.caps };
        let colour = |x, y| {
            let zone = face.zone(x, y);
            let base = match (x, y) {
                (0, 0) => centre,
                (0, _) | (_, 0) => colours.edges,
                _ => colours.corners,
            };
            let shaded = shade(rgb(base), normal);
            if lit == Some(zone) {
                shaded.lerp_to_gamma(cp.hover, 0.8)
            } else if active == Some(zone) {
                shaded.lerp_to_gamma(cp.hover, 0.18)
            } else {
                shaded
            }
        };
        for (x, xb) in BANDS {
            for (y, yb) in BANDS {
                fill(p, &face.quad(xb, yb, &seen), colour(x, y));
            }
        }
        let ground = colour(0, 0);
        let outline = face.quad([-1., 1.], [-1., 1.], &seen);
        edges(p, &outline, Stroke::new(0.9, tone(ground, 0.48)));
        let divider = Stroke::new(0.5, tone(ground, 0.66));
        for i in [-INNER, INNER] {
            p.line_segment([seen.at(face.point(-1., i)), seen.at(face.point(1., i))], divider);
            p.line_segment([seen.at(face.point(i, -1.)), seen.at(face.point(i, 1.))], divider);
        }
        label(p, &seen, face, ground);
    }
    let edge = if crate::style::canvas_dark() { Color32::from_rgb(188, 197, 210) } else { Color32::from_rgb(74, 87, 104) };
    let home_lit = hover.is_some_and(|at| home.contains(at));
    crate::icons::paint(p, crate::icons::Icon::Home, home, if home_lit { cp.hover } else { edge });
}

/// Map the glyphs onto the face so they follow the cube. Fade out thin faces before the text becomes illegible.
fn label(p: &Painter, seen: &Seen, face: Face, ground: Color32) {
    let normal = face.normal.map(f64::from);
    let alpha = ((dot(normal, seen.back) - 0.18) / 0.18).clamp(0.0, 1.0) as f32;
    if alpha <= 0.0 {
        return;
    }
    let ink = if light(ground) { Color32::from_rgb(24, 32, 43) } else { Color32::WHITE };
    let galley = p.layout_no_wrap(t(face.name).to_string(), crate::style::semibold_for(p, LABEL), ink);
    let size = galley.rect.size();
    let (right, up) = if face.normal[2] == 0 { (face.right, face.up) } else { upright(seen, normal, &[face.right, face.up]) };
    let k = (1.0 / seen.scale).min(2.0 * INNER * 0.93 / f64::from(size.x.max(size.y).max(1.0)));
    let middle = normal;
    let place = |x: f32, y: f32| {
        let dx = f64::from(x - size.x / 2.0) * k;
        let dy = -f64::from(y - size.y / 2.0) * k;
        seen.at(add(middle, add(scale(right, dx), scale(up, dy))))
    };
    let atlas = p.fonts(|f| f.font_image_resolution());
    let uv = vec2(1.0 / atlas[0].max(1) as f32, 1.0 / atlas[1].max(1) as f32);
    let mut mesh = Mesh::with_texture(TextureId::default());
    for row in &galley.rows {
        let first = mesh.vertices.len() as u32;
        mesh.indices.extend(row.row.visuals.mesh.indices.iter().map(|i| i + first));
        mesh.vertices.extend(row.row.visuals.mesh.vertices.iter().map(|v| {
            let at = row.pos + v.pos.to_vec2();
            Vertex { pos: place(at.x, at.y), uv: pos2(v.uv.x * uv.x, v.uv.y * uv.y), color: v.color.gamma_multiply(alpha) }
        }));
    }
    p.add(egui::Shape::mesh(mesh));
}

/// Of `rights` (and each turned the other way), the way along a face whose outward normal is `normal` that reads most upright
/// from `seen`: the way the lettering runs, and the way up it.
fn upright(seen: &Seen, normal: P3, rights: &[P3]) -> (P3, P3) {
    let mut best = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], f64::NEG_INFINITY);
    for r in rights.iter().flat_map(|r| [*r, scale(*r, -1.0)]) {
        let up = cross(normal, r);
        let score = dot(r, seen.right) + dot(up, seen.up);
        if score > best.2 {
            best = (r, up, score);
        }
    }
    (best.0, best.1)
}

/// Where the house stands in view `view`: left of `corner` (the navigation bar's top left corner, or the view's), level
/// with it. None where the view is too small to hold it.
pub(crate) fn rect(view: Rect, corner: Pos2) -> Option<Rect> {
    let rect = Rect::from_min_size(pos2(corner.x - GAP - SIZE, corner.y), vec2(SIZE, SIZE));
    view.shrink(2.0).contains_rect(rect).then_some(rect)
}

/// Where the house stands in a view with no navigation bar (the family's): in its top right corner.
pub(crate) fn corner(view: Rect) -> Pos2 {
    view.right_top() + vec2(-6.0, 12.0)
}

/// Whether `at` is on `gizmo` standing at `nav`: the house or its Home, or the triad.
pub(crate) fn on_gizmo(gizmo: Gizmo, nav: Nav, at: Pos2) -> bool {
    match gizmo {
        Gizmo::House => on(nav.canvas, nav.corner, at),
        Gizmo::Triad => Orbit::triad_rect(nav.canvas, nav.corner).is_some_and(|r| r.contains(at)),
    }
}

/// Whether `at` is on the house or its Home, standing left of `corner` in `view`.
pub(crate) fn on(view: Rect, corner: Pos2, at: Pos2) -> bool {
    rect(view, corner).is_some_and(|r| r.contains(at) || home_rect(r).contains(at))
}

/// The views of a family the house can orient its {3D} to: its plans from above and below, its elevations from their sides.
pub(crate) fn family_views() -> Vec<(Kind, String, Target)> {
    use bimcraft_core::family::views::{Side, Which};
    Which::ALL
        .into_iter()
        .map(|w| match w {
            Which::Plan => (Kind::FloorPlan, t("Ref. Level").to_string(), Target::Look(-90.0, STEEPEST)),
            Which::Ceiling => (Kind::CeilingPlan, t("Ref. Level").to_string(), Target::Look(-90.0, -STEEPEST)),
            Which::Elevation(side) => {
                let azimuth = match side {
                    Side::Front => -90.0,
                    Side::Back => 90.0,
                    Side::Left => 180.0,
                    Side::Right => 0.0,
                };
                (Kind::Elevation, t(side.name()).to_string(), Target::Look(azimuth, 0.0))
            }
        })
        .collect()
}

/// Home, the house icon over the cube's top left corner.
pub(crate) fn home_rect(house: Rect) -> Rect {
    Rect::from_min_size(house.left_top() + vec2(-2.0, -4.0), vec2(18.0, 18.0))
}

/// Which way a 3D view is turned from its corner: the view house or the navigation triad, never both. The project's 3D view
/// shows the house unless the user picks the triad; the family's {3D} the triad unless the user picks the house (both menus
/// offer the choice, and Settings keeps it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gizmo {
    #[default]
    House,
    Triad,
}

impl Gizmo {
    fn word(self) -> &'static str {
        match self {
            Gizmo::House => "house",
            Gizmo::Triad => "triad",
        }
    }

    fn read(v: &Value, base: Gizmo) -> Gizmo {
        match v.as_str() {
            Some("house") => Gizmo::House,
            Some("triad") => Gizmo::Triad,
            _ => base,
        }
    }
}

/// The gizmo each kind of 3D view shows: the project's, and the families'.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gizmos {
    pub project: Gizmo,
    pub family: Gizmo,
}

impl Default for Gizmos {
    fn default() -> Self {
        Gizmos { project: Gizmo::House, family: Gizmo::Triad }
    }
}

impl Gizmos {
    pub(crate) fn to_json(self) -> Value {
        json!({"project": self.project.word(), "family": self.family.word()})
    }

    /// What `v` says, each of its two read alone; what it doesn't say (or says wrong) as `base` has it.
    pub(crate) fn from_json(v: &Value, base: Gizmos) -> Gizmos {
        Gizmos { project: Gizmo::read(&v["project"], base.project), family: Gizmo::read(&v["family"], base.family) }
    }
}

/// Where a 3D view's gizmo stands: `canvas`, the part of the window the view's picture takes (in the family editor, above
/// the view's own pane too, under the ribbon as the project's), and `corner`, which it stands left of, level with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Nav {
    pub canvas: Rect,
    pub corner: Pos2,
}

/// What a view of the project or of a family can be oriented to, as the house's menu lists it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Target {
    /// A view of the project (with `true`, a level's reflected ceiling plan): the core's `orient_to_view` says how.
    View(Id, bool),
    /// A family's view, which looks from a side: the camera's azimuth and elevation.
    Look(f64, f64),
}

/// What the gizmo's menu (the house's or the triad's) offers: whether the view is in perspective (none where it can't be),
/// the current axonometric preset, whether it shows the un-oriented default 3D view, the views to orient to by kind (each
/// with its name) and which one is current, and which gizmo shows.
#[derive(Clone, Debug, Default)]
pub(crate) struct Menu {
    pub perspective: Option<bool>,
    pub axonometric: Option<&'static str>,
    pub default_orientation: bool,
    pub views: Vec<(Kind, String, Target)>,
    pub current: Option<Target>,
    pub gizmo: Gizmo,
}

/// What the house was asked for in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Ask {
    /// A click on a zone: look from it (azimuth, elevation).
    Look(f64, f64),
    /// A drag on the house, by this much on screen: orbit.
    Turn(egui::Vec2),
    /// Home, by its icon or the menu.
    Home,
    /// Back to the un-oriented, uncut default 3D view of the whole model.
    Default3D,
    Fit,
    /// Perspective (true) or parallel.
    Perspective(bool),
    /// An axonometric preset: isometric, military, cavalier or free.
    Axonometric(&'static str),
    Orient(Target),
    /// Cube Colors…
    Colours,
    /// The house or the triad instead.
    Gizmo(Gizmo),
}

/// Where the pointer was over the house in the last frame it was shown.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Over {
    /// Over its square (or dragging it), and where.
    pub at: Option<Pos2>,
    pub dragging: bool,
}

impl Orbit {
    /// The house's widget for the frame, over the view's own in `view`, left of `corner`: what the pointer is over, and what
    /// a click, a drag or its menu (`menu`, asked for only while it is open) asks for. The camera it works from is the one on
    /// screen, which the user sees. Its square, where it stands.
    pub(crate) fn house_input(&mut self, ui: &Ui, view: Rect, corner: Pos2, menu: &dyn Fn() -> Menu) -> (Option<Ask>, Option<Rect>) {
        let was_dragging = self.house.dragging;
        self.house = Over::default();
        let (Some(cam), Some(rect)) = (self.camera, rect(view, corner)) else { return (None, None) };
        let home = home_rect(rect);
        let response = ui.interact(rect.union(home), ui.scope_id().with("view-house"), Sense::click_and_drag());
        let mut ask = None;
        let zone_of = |at: Pos2| if home.contains(at) { None } else { zone_at(&cam, rect, at) };
        if let Some(at) = response.hover_pos() {
            self.house.at = Some(at);
            if home.contains(at) || zone_of(at).is_some() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
        }
        if response.dragged() && (was_dragging || response.drag_started()) {
            self.house.dragging = true;
            self.house.at = response.interact_pointer_pos().or(self.house.at);
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            let d = response.drag_delta();
            if d != egui::Vec2::ZERO {
                ask = Some(Ask::Turn(d));
            }
        }
        if response.clicked()
            && let Some(at) = response.interact_pointer_pos()
        {
            ask = if home.contains(at) { Some(Ask::Home) } else { zone_of(at).map(look).map(|(a, e)| Ask::Look(a, e)) };
        }
        response.context_menu(|ui| {
            if let Some(chosen) = menu_items(ui, &menu()) {
                ask = Some(chosen);
                ui.close();
            }
        });
        (ask, Some(rect))
    }

    /// The house drawn over the view in `view`, left of `corner`, as `cam` shows it, in `colours`.
    pub(crate) fn house_draw(&self, p: &Painter, view: Rect, corner: Pos2, cam: &Camera, colours: &Colours) {
        let Some(rect) = rect(view, corner) else { return };
        draw(p, cam, rect, self.house.at, colours);
    }

    /// The gizmo that shows, drawn at `nav` as `cam` turns it (the house in `colours`).
    pub(crate) fn nav_draw(&self, p: &Painter, nav: Nav, cam: &Camera, colours: &Colours) {
        match self.gizmo {
            Gizmo::House => self.house_draw(p, nav.canvas, nav.corner, cam, colours),
            Gizmo::Triad => self.triad_draw(p, nav.canvas, nav.corner, cam),
        }
    }
}

/// The house's menu, as the ViewCube's, and the triad's: what was chosen.
pub(crate) fn menu_items(ui: &mut Ui, menu: &Menu) -> Option<Ask> {
    let mut chosen = None;
    if ui.button(t(msg!("Go Home"))).clicked() {
        chosen = Some(Ask::Home);
    }
    if ui.button(t("Zoom to Fit")).clicked() {
        chosen = Some(Ask::Fit);
    }
    if let Some(on) = menu.perspective {
        ui.separator();
        if ui.radio(on, t(msg!("Perspective"))).clicked() && !on {
            chosen = Some(Ask::Perspective(true));
        }
        if ui.radio(!on, t(msg!("Parallel"))).clicked() && on {
            chosen = Some(Ask::Perspective(false));
        }
        ui.menu_button(t(msg!("Axonometric")), |ui| {
            for (label, kind) in [
                (msg!("Isometric"), "isometric"),
                (msg!("Military"), "military"),
                (msg!("Cavalier"), "cavalier"),
                (msg!("Free Axonometric"), "free"),
            ] {
                let active = menu.axonometric == Some(kind);
                if ui.radio(active, t(label)).clicked() && !active {
                    chosen = Some(Ask::Axonometric(kind));
                    ui.close();
                }
            }
        });
    }
    ui.separator();
    ui.menu_button(t(msg!("Orient to View")), |ui| {
        if ui.radio(menu.default_orientation, t(msg!("Default 3D View"))).clicked() && !menu.default_orientation {
            chosen = Some(Ask::Default3D);
            ui.close();
        }
        ui.separator();
        for kind in Kind::ALL {
            let views: Vec<_> = menu.views.iter().filter(|v| v.0 == kind).collect();
            if views.is_empty() {
                continue;
            }
            ui.menu_button(t(kind.name()), |ui| {
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for (_, name, target) in views {
                        let active = menu.current == Some(*target);
                        if ui.radio(active, name.as_str()).clicked() && !active {
                            chosen = Some(Ask::Orient(*target));
                            ui.close();
                        }
                    }
                });
            });
        }
    });
    ui.separator();
    for (gizmo, label) in [(Gizmo::House, msg!("Orientation Cube")), (Gizmo::Triad, msg!("Navigation Triad"))] {
        if ui.radio(menu.gizmo == gizmo, t(label)).clicked() && menu.gizmo != gizmo {
            chosen = Some(Ask::Gizmo(gizmo));
        }
    }
    if ui.button(t(msg!("Cube Colors…"))).clicked() {
        chosen = Some(Ask::Colours);
    }
    chosen
}

/// A camera's glide toward another, a click's turn and then its fit: where it started, where it goes, how far it has come
/// (0 to 1), and whether the view fits the model once it arrives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Glide {
    pub from: Camera,
    pub to: Camera,
    pub done: f64,
    pub then_fit: bool,
}

impl Glide {
    /// The camera `done` of the way there, eased in and out: the short way round, the scale by ratio.
    pub(crate) fn at(&self) -> Camera {
        let s = self.done.clamp(0.0, 1.0);
        let s = s * s * (3.0 - 2.0 * s);
        let turn = (self.to.azimuth - self.from.azimuth + 540.0).rem_euclid(360.0) - 180.0;
        let ratio = if self.from.scale > 0.0 && self.to.scale > 0.0 { (self.to.scale / self.from.scale).powf(s) } else { 1.0 };
        Camera {
            azimuth: self.from.azimuth + turn * s,
            elevation: self.from.elevation + (self.to.elevation - self.from.elevation) * s,
            scale: self.from.scale * ratio,
            target: std::array::from_fn(|i| self.from.target[i] + (self.to.target[i] - self.from.target[i]) * s),
            ..self.to
        }
    }
}

/// Cube Colors, with a swatch for each kind of surface and Reset. Whether it stays open.
pub(crate) fn colours_dialog(ctx: &egui::Context, colours: &mut Colours) -> bool {
    let mut open = true;
    let modal = crate::popup::Modal::new(egui::Id::unique("view-house-colours"), t(msg!("Cube Colors")))
        .icon(crate::icons::Icon::Theme)
        .width(320.0)
        .show(ctx, |ui| {
            crate::popup::body(ui, |ui| {
                egui::Grid::new("view-house-colours-grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    for (label, c) in [
                        (msg!("Top and Bottom"), &mut colours.caps),
                        (msg!("Sides"), &mut colours.sides),
                        (msg!("Edge Bands"), &mut colours.edges),
                        (msg!("Corners"), &mut colours.corners),
                    ] {
                        ui.label(t(label));
                        crate::colour::srgb(ui, c);
                        ui.end_row();
                    }
                });
            });
            crate::popup::footer(ui, |ui| {
                if ui.button(t("Close")).clicked() {
                    open = false;
                }
                if ui.button(t(msg!("Reset"))).clicked() {
                    *colours = Colours::default();
                }
            });
        });
    open && !modal.should_close()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cam(azimuth: f64, elevation: f64) -> Camera {
        Camera { azimuth, elevation, scale: 1.0, target: [0.0; 3], width: 100, height: 100, lens: None, oblique: None }
    }

    fn square() -> Rect {
        Rect::from_min_size(pos2(100.0, 50.0), vec2(SIZE, SIZE))
    }

    #[test]
    fn the_home_view_shows_top_front_and_right() {
        let seen = sides_seen(&cam(-45.0, 30.0), square());
        let names: Vec<&str> = seen.iter().map(|s| s.1).collect();
        assert_eq!(names, ["TOP", "FRONT", "RIGHT"]);
    }

    #[test]
    fn all_twenty_six_directions_project_and_pick_on_each_visible_face() {
        let rect = square();
        for x in -1..=1 {
            for y in -1..=1 {
                for z in -1..=1 {
                    let zone = [x, y, z];
                    if zone == [0, 0, 0] {
                        continue;
                    }
                    let (az, el) = look(zone);
                    let c = cam(az, el);
                    let seen = Seen::new(&c, rect);
                    let count = zone.iter().filter(|v| **v != 0).count();
                    let points = zone_points(&c, rect, zone);
                    assert_eq!(points.len(), count, "{zone:?} is visible on each adjoining face");
                    for at in points {
                        assert!(rect.contains(at) && !home_rect(rect).contains(at), "{zone:?} lies within the cube");
                        assert_eq!(zone_at(&c, rect, at), Some(zone), "{zone:?} picks where it is drawn");
                    }
                    let direction = zone.map(f64::from);
                    assert!(dot(seen.back, direction) / dot(direction, direction).sqrt() > 0.99, "{zone:?} looks from its direction");
                }
            }
        }
    }

    #[test]
    fn a_glide_turns_the_short_way_round_and_arrives() {
        let g = Glide { from: cam(170.0, 0.0), to: cam(-170.0, 30.0), done: 0.5, then_fit: true };
        let mid = g.at();
        assert!((mid.azimuth - 180.0).abs() < 1e-9 && (mid.elevation - 15.0).abs() < 1e-9, "{mid:?}");
        let end = Glide { done: 1.0, ..g }.at();
        assert!(((end.azimuth - -170.0).rem_euclid(360.0)).abs() < 1e-9);
    }

    #[test]
    fn legacy_colours_keep_custom_values_and_upgrade_the_shipped_palette() {
        let c = Colours { caps: [1, 2, 3], ..Colours::default() };
        assert_eq!(Colours::from_json(&c.to_json(), Colours::default()), c);
        let v = json!({"roof": "red", "door": [300, 0, 0]});
        assert_eq!(Colours::from_json(&v, Colours::default()), Colours::default());
        let legacy = json!({
            "roof": [96, 98, 104], "walls": [238, 233, 222], "door": [168, 112, 62], "window": [150, 196, 226]
        });
        assert_eq!(Colours::from_json(&legacy, Colours::default()), Colours::default());
    }
}
