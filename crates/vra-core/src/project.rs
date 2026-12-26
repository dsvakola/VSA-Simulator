//! A student's project: the breadboard, the parts placed on or around it, and
//! the jumper wires. Saved as JSON in a `.vsasim` file.

use crate::breadboard::{BreadboardKind, BreadboardPlacement, Breadboards, FIRST_BOARD, PITCH};
use crate::catalogue::{self, PartDef};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

pub const FILE_FORMAT_VERSION: u32 = 3;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub format: u32,
    /// The one breadboard of a project saved before format 3. Format 3 keeps
    /// it as `none` and lists every breadboard in `breadboards`.
    #[serde(default = "no_breadboard")]
    pub breadboard: BreadboardKind,
    /// The breadboards on the workspace, drawn in this order.
    #[serde(default)]
    pub breadboards: Vec<BreadboardPlacement>,
    #[serde(default)]
    pub parts: Vec<PlacedPart>,
    #[serde(default)]
    pub wires: Vec<Wire>,
}

impl Default for Project {
    fn default() -> Self {
        Project {
            format: FILE_FORMAT_VERSION,
            breadboard: BreadboardKind::None,
            breadboards: vec![BreadboardPlacement {
                id: FIRST_BOARD.to_string(),
                kind: BreadboardKind::Half,
                x: 0.0,
                y: 0.0,
                locked: false,
            }],
            parts: Vec::new(),
            wires: Vec::new(),
        }
    }
}

fn no_breadboard() -> BreadboardKind {
    BreadboardKind::None
}

/// The breadboards of a project: its list, or the single breadboard of a
/// project saved before format 3, at the origin.
pub fn breadboards(project: &Project) -> Vec<BreadboardPlacement> {
    if project.breadboards.is_empty() && project.breadboard != BreadboardKind::None {
        vec![BreadboardPlacement {
            id: FIRST_BOARD.to_string(),
            kind: project.breadboard,
            x: 0.0,
            y: 0.0,
            locked: false,
        }]
    } else {
        project.breadboards.clone()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacedPart {
    pub id: String,
    pub kind: String,
    /// Position of the part's origin on the workspace (breadboard at 0, 0).
    pub x: f32,
    pub y: f32,
    /// Turn in degrees, clockwise, about the centre of the part. Any angle.
    #[serde(default)]
    pub rotation: f32,
    /// Mirror left-right (applied before turning).
    #[serde(default)]
    pub flip_h: bool,
    /// Mirror top-bottom (applied before turning).
    #[serde(default)]
    pub flip_v: bool,
    /// Settings such as a resistor's value or an LED's colour.
    #[serde(default)]
    pub props: BTreeMap<String, String>,
    /// Bendable legs that were stretched or bent, by pin name. Each holds the
    /// leg's bend points and, last, its end, in the part's own coordinates.
    /// The pin is where the leg ends.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub legs: BTreeMap<String, Vec<Point>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum Endpoint {
    /// A breadboard hole, for example `a12`.
    Hole { hole: String },
    /// A pin of a placed part.
    Pin { part: String, pin: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wire {
    pub id: String,
    pub from: Endpoint,
    pub to: Endpoint,
    pub color: String,
    /// Bend points between the two ends, in workspace units.
    #[serde(default)]
    pub points: Vec<Point>,
    /// Drawn as a smooth curve through the bend points instead of straight lines.
    #[serde(default)]
    pub curved: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

/// One electrical connection: everything in it is joined together.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Net {
    /// Pins, written as `partId:pinName`.
    pub pins: Vec<String>,
    /// Breadboard strips in this net.
    pub strips: Vec<u32>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Connections {
    pub nets: Vec<Net>,
    /// Which hole each pin sits in, for pins that are on the breadboard.
    pub pin_holes: BTreeMap<String, String>,
    /// Problems worth showing the student, for example a wire to a part that
    /// no longer exists.
    pub warnings: Vec<String>,
}

/// The name a part is shown with: the student's own name for it, or for
/// example "LED 2". Two boards of the same kind are numbered as well. The
/// window uses the same rule (Editor.label).
pub fn label(project: &Project, part: &PlacedPart, def: &PartDef) -> String {
    if let Some(own) = part.props.get("label").map(|l| l.trim()) {
        if !own.is_empty() {
            return own.to_string();
        }
    }
    let alone = || project.parts.iter().filter(|p| p.kind == part.kind).count() < 2;
    if def.category == catalogue::Category::Boards && alone() {
        return def.name.to_string();
    }
    // The number at the end of the id: "9v1" is part 1.
    let digits = part
        .id
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .count();
    format!("{} {}", def.name, &part.id[part.id.len() - digits..])
        .trim()
        .to_string()
}

/// Where a pin of a placed part lands on the workspace.
pub fn pin_position(part: &PlacedPart, def: &PartDef, pin: &str) -> Option<(f32, f32)> {
    let p = def.pins.iter().find(|p| p.name == pin)?;
    if let Some(end) = part.legs.get(pin).and_then(|l| l.last()) {
        return Some(transform(part, def, end.x, end.y));
    }
    Some(transform(part, def, p.x, p.y))
}

/// Maps a point of a part's drawing to the workspace: mirror, then turn about
/// the centre of the part, then move to the part's position. Results are
/// rounded to 1/1000 so whole angles give exact hole positions.
pub fn transform(part: &PlacedPart, def: &PartDef, x: f32, y: f32) -> (f32, f32) {
    let (w, h) = (def.width, def.height);
    let x = if part.flip_h { w - x } else { x };
    let y = if part.flip_v { h - y } else { y };
    let (cx, cy) = (w / 2.0, h / 2.0);
    let (dx, dy) = ((x - cx) as f64, (y - cy) as f64);
    let a = (part.rotation as f64).to_radians();
    let (s, c) = a.sin_cos();
    let rx = dx * c - dy * s;
    let ry = dx * s + dy * c;
    let r = |v: f64| ((v * 1000.0).round() / 1000.0) as f32;
    (part.x + cx + r(rx), part.y + cy + r(ry))
}

/// The IR obstacle sensor of the versions before 1.1.0: it lay on its side in
/// a box of this size, with VCC, GND and OUT along the bottom.
const LYING_IR_SENSOR: (&str, f32, f32) = ("ir-sensor", 60.0, 30.0);

/// Stands an old IR obstacle sensor up. The pins of the upright one are the
/// other way round, so it is mirrored: every pin stays where it was.
fn stand_up(p: &mut PlacedPart) {
    let (kind, w, h) = LYING_IR_SENSOR;
    if p.kind != kind {
        return;
    }
    let Some(def) = catalogue::find("ir-obstacle") else {
        return;
    };
    // From the middle of the old box to the middle of the new one.
    let up = (h - def.height) / 2.0 * if p.flip_v { -1.0 } else { 1.0 };
    let (s, c) = (p.rotation as f64).to_radians().sin_cos();
    let r = |v: f64| ((v * 1000.0).round() / 1000.0) as f32;
    let (cx, cy) = (
        p.x + w / 2.0 + r(-(up as f64) * s),
        p.y + h / 2.0 + r(up as f64 * c),
    );
    p.x = cx - def.width / 2.0;
    p.y = cy - def.height / 2.0;
    p.flip_h = !p.flip_h;
    p.kind = def.kind.to_string();
}

/// Development boards whose header pins moved in format 3.
const DEV_BOARDS: [&str; 4] = ["dev-8051", "dev-atmega8", "dev-atmega16", "dev-atmega128"];

/// Brings a project saved by an older version up to date.
pub fn upgrade(mut project: Project) -> Project {
    if project.format < 2 {
        // Format 1 stored the corner of the turned box and allowed only quarter
        // turns. Format 2 stores the corner of the unturned box and turns about
        // the centre, so move each part to keep it in the same place.
        let defs = catalogue::catalogue();
        for p in &mut project.parts {
            let size = if p.kind == LYING_IR_SENSOR.0 {
                Some((LYING_IR_SENSOR.1, LYING_IR_SENSOR.2))
            } else {
                defs.iter()
                    .find(|d| d.kind == p.kind)
                    .map(|d| (d.width, d.height))
            };
            if let Some((w, h)) = size {
                let quarter = (p.rotation as i32).rem_euclid(360);
                let (rw, rh) = if quarter == 90 || quarter == 270 {
                    (h, w)
                } else {
                    (w, h)
                };
                let (cx, cy) = (p.x + rw / 2.0, p.y + rh / 2.0);
                p.x = cx - w / 2.0;
                p.y = cy - h / 2.0;
            }
        }
        project.format = 2;
    }
    if project.format < 3 {
        // Format 3 brought the header rows of the development boards 0.9 inch
        // apart, to plug into a double breadboard as an ESP32 does. Keep the
        // top row where it was.
        for p in &mut project.parts {
            if DEV_BOARDS.contains(&p.kind.as_str()) {
                p.y += 5.0;
            }
        }
        project.format = FILE_FORMAT_VERSION;
    }
    project.parts.iter_mut().for_each(stand_up);
    project.breadboards = breadboards(&project);
    project.breadboard = BreadboardKind::None;
    crate::examples::attach_code(&mut project);
    project
}

struct UnionFind(Vec<usize>);

impl UnionFind {
    fn new(n: usize) -> Self {
        UnionFind((0..n).collect())
    }
    fn find(&mut self, a: usize) -> usize {
        let mut r = a;
        while self.0[r] != r {
            r = self.0[r];
        }
        let mut c = a;
        while self.0[c] != r {
            let next = self.0[c];
            self.0[c] = r;
            c = next;
        }
        r
    }
    fn join(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.0[ra] = rb;
        }
    }
}

/// How far (in 0.01 inch) a pin or leg end may be from a hole's centre and
/// still sit in it: 0.35 of the hole pitch. The nearest hole wins. This
/// matters when parts are placed with Align to grid off, and for the power
/// rails, which are not on the same 0.1 inch grid as the terminal rows.
pub const HOLE_REACH: f32 = 0.35 * PITCH;

/// Works out which pins and breadboard strips are joined.
pub fn connections(project: &Project) -> Connections {
    let board = Breadboards::new(&breadboards(project));
    let strips = board.strip_count as usize;
    let defs: HashMap<String, PartDef> = catalogue::catalogue()
        .into_iter()
        .map(|d| (d.kind.to_string(), d))
        .collect();

    // Node numbers: strips first, then every pin of every part.
    let mut pin_index: HashMap<String, usize> = HashMap::new();
    let mut pin_names: Vec<String> = Vec::new();
    let mut warnings = Vec::new();
    for part in &project.parts {
        match defs.get(&part.kind) {
            Some(def) => {
                for p in &def.pins {
                    let key = format!("{}:{}", part.id, p.name);
                    pin_index.insert(key.clone(), strips + pin_names.len());
                    pin_names.push(key);
                }
            }
            None => warnings.push(format!("Unknown part type \"{}\" was skipped.", part.kind)),
        }
    }
    let mut uf = UnionFind::new(strips + pin_names.len());

    // Holes by grid cell, to find the hole a pin sits in quickly.
    let cell = |v: f32| (v / PITCH).floor() as i32;
    let mut by_cell: HashMap<(i32, i32), Vec<&crate::breadboard::Hole>> = HashMap::new();
    for h in &board.holes {
        by_cell.entry((cell(h.x), cell(h.y))).or_default().push(h);
    }
    // Parts made for breadboards (and bendable leg ends) sit in the nearest
    // hole within HOLE_REACH. Boards and modules lying over the breadboard
    // only join a hole their pin sits exactly in.
    let hole_at = |x: f32, y: f32, reach: f32| -> Option<&crate::breadboard::Hole> {
        let (cx, cy) = (cell(x), cell(y));
        let mut best: Option<(&crate::breadboard::Hole, f32)> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for &h in by_cell.get(&(cx + dx, cy + dy)).into_iter().flatten() {
                    let d = (h.x - x).hypot(h.y - y);
                    if d <= reach && best.is_none_or(|(_, bd)| d < bd) {
                        best = Some((h, d));
                    }
                }
            }
        }
        best.map(|(h, _)| h)
    };

    let mut pin_holes = BTreeMap::new();
    for part in &project.parts {
        let Some(def) = defs.get(&part.kind) else {
            continue;
        };
        for p in &def.pins {
            let key = format!("{}:{}", part.id, p.name);
            let Some((x, y)) = pin_position(part, def, &p.name) else {
                continue;
            };
            let reach = if def.breadboard_friendly || part.legs.contains_key(&p.name) {
                HOLE_REACH
            } else {
                0.5
            };
            if let Some(h) = hole_at(x, y, reach) {
                if let Some(&i) = pin_index.get(&key) {
                    uf.join(i, h.strip as usize);
                    pin_holes.insert(key, h.id.clone());
                }
            }
        }
        for group in &def.joined {
            let ids: Vec<usize> = group
                .iter()
                .filter_map(|n| pin_index.get(&format!("{}:{n}", part.id)).copied())
                .collect();
            for w in ids.windows(2) {
                uf.join(w[0], w[1]);
            }
        }
    }

    let node_of = |e: &Endpoint| -> Option<usize> {
        match e {
            Endpoint::Hole { hole } => board.hole(hole).map(|h| h.strip as usize),
            Endpoint::Pin { part, pin } => pin_index.get(&format!("{part}:{pin}")).copied(),
        }
    };
    for w in &project.wires {
        match (node_of(&w.from), node_of(&w.to)) {
            (Some(a), Some(b)) => uf.join(a, b),
            _ => warnings.push("A wire is not connected at one end.".to_string()),
        }
    }

    // Gather nets that hold at least one pin, or two or more strips.
    let mut groups: BTreeMap<usize, Net> = BTreeMap::new();
    for s in 0..strips {
        let r = uf.find(s);
        groups.entry(r).or_default().strips.push(s as u32);
    }
    for (i, name) in pin_names.iter().enumerate() {
        let r = uf.find(strips + i);
        groups.entry(r).or_default().pins.push(name.clone());
    }
    let nets = groups
        .into_values()
        .filter(|n| !n.pins.is_empty() || n.strips.len() > 1)
        .collect();

    Connections {
        nets,
        pin_holes,
        warnings,
    }
}

/// Checks a project read from a file and explains the first problem found.
pub fn validate(project: &Project) -> Result<(), String> {
    if project.format > FILE_FORMAT_VERSION {
        return Err(
            "This project was saved by a newer version of VSA Simulator. Please update the app."
                .to_string(),
        );
    }
    let mut ids = std::collections::HashSet::new();
    for p in &project.parts {
        if !ids.insert(p.id.as_str()) {
            return Err(format!("Two parts share the id \"{}\".", p.id));
        }
        if !p.rotation.is_finite() {
            return Err(format!("Part \"{}\" has an invalid rotation.", p.id));
        }
        if !p.x.is_finite() || !p.y.is_finite() {
            return Err(format!("Part \"{}\" has an invalid position.", p.id));
        }
        let bad_leg = p
            .legs
            .values()
            .flatten()
            .any(|q| !q.x.is_finite() || !q.y.is_finite());
        if bad_leg {
            return Err(format!("Part \"{}\" has an invalid leg.", p.id));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::breadboard::BreadboardLayout;

    fn part(id: &str, kind: &str, x: f32, y: f32) -> PlacedPart {
        PlacedPart {
            id: id.into(),
            kind: kind.into(),
            x,
            y,
            rotation: 0.0,
            flip_h: false,
            flip_v: false,
            props: BTreeMap::new(),
            legs: BTreeMap::new(),
        }
    }

    /// An IR sensor of an older version stands up, and each of its pins stays
    /// where it was, however it was turned or mirrored.
    #[test]
    fn old_ir_sensor_stands_up_and_keeps_its_pins() {
        let old = catalogue::PartDef {
            width: LYING_IR_SENSOR.1,
            height: LYING_IR_SENSOR.2,
            ..catalogue::find("ir-obstacle").expect("kind")
        };
        for rotation in [0.0, 90.0, 180.0, -90.0, 30.0] {
            for (flip_h, flip_v) in [(false, false), (true, false), (false, true), (true, true)] {
                let mut p = part("ir1", LYING_IR_SENSOR.0, 74.0, 94.0);
                p.rotation = rotation;
                p.flip_h = flip_h;
                p.flip_v = flip_v;
                let was = [("VCC", 20.0), ("GND", 30.0), ("OUT", 40.0)]
                    .map(|(name, x)| (name, transform(&p, &old, x, 30.0)));
                let project = upgrade(Project {
                    parts: vec![p],
                    ..Project::default()
                });
                let p = &project.parts[0];
                assert_eq!(p.kind, "ir-obstacle");
                let def = catalogue::find("ir-obstacle").expect("kind");
                for (name, (x, y)) in was {
                    let (nx, ny) = pin_position(p, &def, name).expect("pin");
                    assert!(
                        (nx - x).abs() < 0.01 && (ny - y).abs() < 0.01,
                        "{name} at {rotation} {flip_h} {flip_v}: {nx},{ny} instead of {x},{y}"
                    );
                }
            }
        }
    }

    /// Places a part so that its first pin sits in the named hole.
    fn on_hole(id: &str, kind: &str, hole: &str) -> PlacedPart {
        let board = BreadboardLayout::new(BreadboardKind::Half);
        let h = board.hole(hole).expect("hole");
        let def = catalogue::find(kind).expect("kind");
        part(id, kind, h.x - def.pins[0].x, h.y - def.pins[0].y)
    }

    fn net_of<'a>(c: &'a Connections, pin: &str) -> Option<&'a Net> {
        c.nets.iter().find(|n| n.pins.iter().any(|p| p == pin))
    }

    #[test]
    fn led_and_resistor_in_same_column_are_joined() {
        let mut p = Project::default();
        // LED anode in a10, cathode in a11; resistor from b11 to b15.
        p.parts.push(on_hole("led1", "led", "a10"));
        p.parts.push(on_hole("r1", "resistor", "b11"));
        let c = connections(&p);
        assert_eq!(c.pin_holes.get("led1:A").map(String::as_str), Some("a10"));
        assert_eq!(c.pin_holes.get("led1:K").map(String::as_str), Some("a11"));
        assert_eq!(c.pin_holes.get("r1:2").map(String::as_str), Some("b15"));
        let k = net_of(&c, "led1:K").expect("net");
        assert!(k.pins.contains(&"r1:1".to_string()));
        assert!(!k.pins.contains(&"led1:A".to_string()));
    }

    #[test]
    fn off_grid_pins_sit_in_the_nearest_hole() {
        // Align to grid off: the resistor is a little off the holes.
        let mut r = on_hole("r1", "resistor", "c10");
        r.x += 2.5;
        r.y -= 2.0;
        let mut p = Project::default();
        p.parts.push(r);
        let c = connections(&p);
        assert_eq!(c.pin_holes.get("r1:1").map(String::as_str), Some("c10"));
        assert_eq!(c.pin_holes.get("r1:2").map(String::as_str), Some("c14"));
        // Too far from any hole: not connected.
        let mut far = on_hole("r1", "resistor", "c10");
        far.x += 4.0;
        p.parts = vec![far];
        assert!(connections(&p).pin_holes.is_empty());
    }

    /// A resistor standing upright with its lower leg at (x, y).
    fn upright(id: &str, x: f32, y: f32) -> PlacedPart {
        let mut r = part(id, "resistor", x - 20.0, y - 40.0 + 15.0);
        r.rotation = 90.0;
        r
    }

    #[test]
    fn upright_parts_reach_all_four_rails() {
        // Rails are not on the terminal rows' 0.1 inch grid, so a part going
        // from the 5-hole groups to a rail lands about 0.02 inch off the hole.
        let board = BreadboardLayout::new(BreadboardKind::Half);
        let at = |id: &str| {
            let h = board.hole(id).expect("hole");
            (h.x, h.y)
        };
        let col = |hole: &str| at(hole).0;
        let cases = [
            // (lower leg hole, other leg's expected rail)
            ("a9", "1", "tn"),
            ("b9", "1", "tp"),
        ];
        for (hole, pin, rail) in cases {
            let (x, y) = at(hole);
            let mut p = Project::default();
            p.parts.push(upright("r1", x, y));
            let c = connections(&p);
            let got = c
                .pin_holes
                .get(&format!("r1:{pin}"))
                .cloned()
                .unwrap_or_default();
            assert!(
                got.starts_with(rail),
                "{hole}: leg {pin} in {got:?}, want {rail}"
            );
            assert!((col(&got) - x).abs() < 0.01);
        }
        // Lower rails: the upper leg sits in i9 or j9, the lower one reaches down.
        for (hole, rail) in [("i9", "bp"), ("j9", "bn")] {
            let (x, y) = at(hole);
            let mut p = Project::default();
            p.parts.push(upright("r1", x, y + 40.0));
            let c = connections(&p);
            assert_eq!(c.pin_holes.get("r1:1").map(String::as_str), Some(hole));
            let got = c.pin_holes.get("r1:2").cloned().unwrap_or_default();
            assert!(
                got.starts_with(rail),
                "{hole}: lower leg in {got:?}, want {rail}"
            );
            // The leg is joined to the whole rail.
            let rail_strip = board.hole(&got).expect("rail hole").strip;
            assert!(net_of(&c, "r1:2")
                .expect("net")
                .strips
                .contains(&rail_strip));
        }
    }

    #[test]
    fn stretched_leg_end_near_a_rail_hole_connects() {
        let board = BreadboardLayout::new(BreadboardKind::Half);
        let j = board.hole("j9").expect("hole");
        let bn = board
            .holes
            .iter()
            .find(|h| h.id.starts_with("bn") && (h.x - j.x).abs() < 0.01)
            .expect("rail hole below j9");
        // Resistor lying in j9-j13, its first leg stretched down near the rail.
        let mut r = on_hole("r1", "resistor", "j9");
        r.legs.insert(
            "1".into(),
            vec![Point {
                x: bn.x - r.x + 1.5,
                y: bn.y - r.y - 2.0,
            }],
        );
        let mut p = Project::default();
        p.parts.push(r);
        let c = connections(&p);
        assert_eq!(c.pin_holes.get("r1:1"), Some(&bn.id));
        assert_eq!(c.pin_holes.get("r1:2").map(String::as_str), Some("j13"));
    }

    #[test]
    fn wire_joins_board_pin_to_hole() {
        let mut p = Project::default();
        p.parts.push(part("uno", "arduino-uno", -400.0, 0.0));
        p.parts.push(on_hole("led1", "led", "c20"));
        p.wires.push(Wire {
            id: "w1".into(),
            from: Endpoint::Pin {
                part: "uno".into(),
                pin: "D13".into(),
            },
            to: Endpoint::Hole { hole: "a20".into() },
            color: "#d32f2f".into(),
            points: Vec::new(),
            curved: false,
        });
        let c = connections(&p);
        let n = net_of(&c, "uno:D13").expect("net");
        assert!(n.pins.contains(&"led1:A".to_string()));
        assert!(c.warnings.is_empty());
        // The Uno is off the breadboard, so its pins sit in no hole.
        assert!(!c.pin_holes.contains_key("uno:D13"));
    }

    #[test]
    fn nano_straddles_and_its_pins_are_separate() {
        let mut p = Project::default();
        p.parts.push(on_hole("nano", "arduino-nano", "d5"));
        let c = connections(&p);
        assert_eq!(c.pin_holes.get("nano:D12").map(String::as_str), Some("d5"));
        assert_eq!(c.pin_holes.get("nano:D13").map(String::as_str), Some("h5"));
        let d12 = net_of(&c, "nano:D12").expect("net");
        assert!(!d12.pins.contains(&"nano:D13".to_string()));
        // Its two GND pins are joined inside the board.
        let gnd = net_of(&c, "nano:GND.1").expect("net");
        assert!(gnd.pins.contains(&"nano:GND.2".to_string()));
    }

    #[test]
    fn push_button_sides_are_joined_internally() {
        let mut p = Project::default();
        p.parts.push(on_hole("b1", "push-button", "e10"));
        let c = connections(&p);
        assert_eq!(c.pin_holes.get("b1:1b").map(String::as_str), Some("f10"));
        let n = net_of(&c, "b1:1a").expect("net");
        assert!(n.pins.contains(&"b1:1b".to_string()));
        assert!(!n.pins.contains(&"b1:2a".to_string()));
    }

    #[test]
    fn stretched_leg_moves_the_pin() {
        let defs = catalogue::catalogue();
        let def = defs
            .iter()
            .find(|d| d.kind == "resistor")
            .expect("resistor");
        let mut r = part("r1", "resistor", 100.0, 100.0);
        r.legs.insert(
            "2".into(),
            vec![Point { x: 45.0, y: 5.0 }, Point { x: 60.0, y: 15.0 }],
        );
        assert_eq!(pin_position(&r, def, "2"), Some((160.0, 115.0)));
        assert_eq!(pin_position(&r, def, "1"), Some((100.0, 105.0)));
    }

    #[test]
    fn rotation_and_flip_move_pins() {
        let def = catalogue::find("resistor").expect("resistor");
        let mut r = part("r1", "resistor", 100.0, 100.0);
        assert_eq!(pin_position(&r, &def, "2"), Some((140.0, 105.0)));
        // A quarter turn clockwise about the centre (120, 105).
        r.rotation = 90.0;
        assert_eq!(pin_position(&r, &def, "1"), Some((120.0, 85.0)));
        assert_eq!(pin_position(&r, &def, "2"), Some((120.0, 125.0)));
        // Any angle works; minus 90 is the same as 270.
        r.rotation = -90.0;
        assert_eq!(pin_position(&r, &def, "1"), Some((120.0, 125.0)));
        r.rotation = 45.0;
        let (x, y) = pin_position(&r, &def, "2").expect("pin");
        assert!((x - 134.142).abs() < 0.01 && (y - 119.142).abs() < 0.01);
        // Flipping swaps the ends.
        r.rotation = 0.0;
        r.flip_h = true;
        assert_eq!(pin_position(&r, &def, "1"), Some((140.0, 105.0)));
    }

    #[test]
    fn old_files_keep_parts_in_place() {
        let def = catalogue::find("resistor").expect("resistor");
        // Format 1: resistor turned 90 degrees, corner of the turned box at (100, 100).
        let mut old = Project {
            format: 1,
            ..Default::default()
        };
        let mut r = part("r1", "resistor", 100.0, 100.0);
        r.rotation = 90.0;
        old.parts.push(r);
        let new = upgrade(old);
        assert_eq!(new.format, FILE_FORMAT_VERSION);
        // Old rule put pin 1 at (100 + 10 - 5, 100 + 0) = (105, 100).
        assert_eq!(pin_position(&new.parts[0], &def, "1"), Some((105.0, 100.0)));
        assert_eq!(pin_position(&new.parts[0], &def, "2"), Some((105.0, 140.0)));
    }

    #[test]
    fn broken_wire_gives_a_warning() {
        let mut p = Project::default();
        p.wires.push(Wire {
            id: "w1".into(),
            from: Endpoint::Hole { hole: "a1".into() },
            to: Endpoint::Pin {
                part: "gone".into(),
                pin: "1".into(),
            },
            color: "#000".into(),
            points: Vec::new(),
            curved: false,
        });
        assert_eq!(connections(&p).warnings.len(), 1);
    }

    #[test]
    fn json_round_trip_and_validation() {
        let mut p = Project::default();
        p.parts.push(on_hole("led1", "led", "a10"));
        let text = serde_json::to_string(&p).expect("json");
        let back: Project = serde_json::from_str(&text).expect("parse");
        assert_eq!(p, back);
        assert!(validate(&back).is_ok());
        let mut bad = back.clone();
        bad.parts.push(bad.parts[0].clone());
        assert!(validate(&bad).is_err());
        bad.parts.pop();
        bad.format = 99;
        assert!(validate(&bad).is_err());
    }

    #[test]
    fn development_boards_plug_into_a_double_breadboard() {
        for (kind, board) in [
            ("dev-8051", BreadboardKind::Double),
            ("dev-atmega8", BreadboardKind::Double),
            ("dev-atmega16", BreadboardKind::Double),
            ("dev-atmega128", BreadboardKind::DoubleFull),
        ] {
            let layout = BreadboardLayout::new(board);
            let h = layout.hole("h1").expect("hole");
            let def = catalogue::find(kind).expect("kind");
            let p = Project {
                breadboards: vec![BreadboardPlacement {
                    id: FIRST_BOARD.into(),
                    kind: board,
                    x: 0.0,
                    y: 0.0,
                    locked: false,
                }],
                parts: vec![part("d1", kind, h.x - def.pins[0].x, h.y - def.pins[0].y)],
                ..Default::default()
            };
            let c = connections(&p);
            assert_eq!(
                c.pin_holes.len(),
                def.pins.len(),
                "{kind}: every pin in a hole"
            );
            // Top row in row h, bottom row in row l: rows f-g and m-o stay free.
            assert!(
                c.pin_holes
                    .values()
                    .all(|h| h.starts_with('h') || h.starts_with('l')),
                "{kind}"
            );
        }
    }

    #[test]
    fn a_second_breadboard_has_its_own_holes() {
        let mut p = Project::default();
        p.breadboards.push(BreadboardPlacement {
            id: "bb2".into(),
            kind: BreadboardKind::Mini,
            x: 500.0,
            y: 0.0,
            locked: false,
        });
        let second = Breadboards::new(&p.breadboards);
        let h = second.hole("bb2:a3").expect("hole");
        let def = catalogue::find("resistor").expect("resistor");
        p.parts.push(part(
            "r1",
            "resistor",
            h.x - def.pins[0].x,
            h.y - def.pins[0].y,
        ));
        p.wires.push(Wire {
            id: "w1".into(),
            from: Endpoint::Hole {
                hole: "bb2:e3".into(),
            },
            to: Endpoint::Hole { hole: "a1".into() },
            color: "red".into(),
            points: vec![],
            curved: false,
        });
        let c = connections(&p);
        assert_eq!(c.pin_holes.get("r1:1").map(String::as_str), Some("bb2:a3"));
        assert!(c.warnings.is_empty());
        let net = net_of(&c, "r1:1").expect("net");
        assert_eq!(
            net.strips.len(),
            2,
            "joined to the first board's column 1 by the wire"
        );
    }

    #[test]
    fn old_projects_get_their_breadboard_listed() {
        let old = Project {
            format: 2,
            breadboard: BreadboardKind::Full,
            breadboards: vec![],
            parts: vec![part("d1", "dev-8051", 0.0, 0.0)],
            wires: vec![],
        };
        let new = upgrade(old);
        assert_eq!(new.breadboard, BreadboardKind::None);
        assert_eq!(new.breadboards.len(), 1);
        assert_eq!(new.breadboards[0].kind, BreadboardKind::Full);
        assert_eq!(new.parts[0].y, 5.0, "top header row stays where it was");
    }
}
