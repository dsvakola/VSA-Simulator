//! Finds typical wiring mistakes of beginners: a part whose legs are both in the
//! same row of holes, a leg left in the air, a power rail without power, or a
//! circuit that is not closed. Only the wiring is looked at, not what the
//! program does, so a hint stays the same while a circuit runs.

use crate::breadboard::Breadboards;
use crate::catalogue::{self, Category, PartDef};
use crate::project::{self, Connections, PlacedPart, Project};
use serde::Serialize;
use std::collections::HashMap;

/// One hint.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Hint {
    /// The part it is about.
    pub part: String,
    pub text: String,
    /// True if it is wrong even while the circuit is still being built.
    pub early: bool,
}

/// Parts that do something visible when a current flows, and the pin that all
/// their current goes through.
fn load_pin(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "led" | "rgb-led" | "rgb-led-2pin" => "K",
        "seven-segment" | "seven-segment-ca" => "COM.1",
        "buzzer" => "-",
        "dc-motor" => "1",
        _ => return None,
    })
}

/// Pins that a module cannot work without.
const NEEDED: [&str; 16] = [
    "VCC", "GND", "VDD", "VSS", "V+", "TRIG", "ECHO", "DATA", "SIG", "OUT", "SDA", "SCL", "IN",
    "RS", "E", "RW",
];

/// How a pin is called in a sentence.
fn leg(kind: &str, pin: &str) -> String {
    match (kind, pin) {
        ("led" | "rgb-led-2pin", "A") => "long leg (+)".into(),
        ("led" | "rgb-led-2pin", "K") => "short leg (−)".into(),
        (_, "+") => "+ leg".into(),
        (_, "-") => "− leg".into(),
        _ => format!("{pin} pin"),
    }
}

/// A power rail of a breadboard, such as "+ rail at the top".
struct Rail {
    plus: bool,
    top: bool,
    net: usize,
}

struct Circuit<'a> {
    project: &'a Project,
    conn: &'a Connections,
    defs: HashMap<&'a str, PartDef>,
    net_of: HashMap<&'a str, usize>,
    /// For each net, the parts on it.
    parts_on: Vec<Vec<usize>>,
    rails: Vec<Rail>,
}

impl<'a> Circuit<'a> {
    fn new(project: &'a Project, conn: &'a Connections) -> Self {
        let mut defs = HashMap::new();
        for d in catalogue::catalogue() {
            defs.insert(d.kind, d);
        }
        let index: HashMap<&str, usize> = project
            .parts
            .iter()
            .enumerate()
            .map(|(i, p)| (p.id.as_str(), i))
            .collect();
        let mut net_of = HashMap::new();
        let mut parts_on = vec![Vec::new(); conn.nets.len()];
        for (n, net) in conn.nets.iter().enumerate() {
            for pin in &net.pins {
                net_of.insert(pin.as_str(), n);
                if let Some(&i) = pin.split_once(':').and_then(|(id, _)| index.get(id)) {
                    parts_on[n].push(i);
                }
            }
        }
        let board = Breadboards::new(&project::breadboards(project));
        let mut rails = Vec::new();
        for h in &board.holes {
            // The first hole of each rail: "tp1" on the first breadboard, "bb2:tp1"
            // on another.
            let id = h.id.rsplit(':').next().unwrap_or(&h.id);
            let (top, plus) = match id {
                "tp1" => (true, true),
                "tn1" => (true, false),
                "bp1" => (false, true),
                "bn1" => (false, false),
                _ => continue,
            };
            if let Some(net) = conn.nets.iter().position(|n| n.strips.contains(&h.strip)) {
                rails.push(Rail { plus, top, net });
            }
        }
        Circuit {
            project,
            conn,
            defs,
            net_of,
            parts_on,
            rails,
        }
    }

    fn def(&self, p: &PlacedPart) -> Option<&PartDef> {
        self.defs.get(p.kind.as_str())
    }

    fn net(&self, p: &PlacedPart, pin: &str) -> Option<usize> {
        self.net_of.get(format!("{}:{pin}", p.id).as_str()).copied()
    }

    /// Whether nothing else is joined to this pin.
    fn open(&self, p: &PlacedPart, pin: &str) -> bool {
        self.net(p, pin)
            .is_some_and(|n| self.conn.nets[n].pins.len() == 1)
    }

    /// Whether a part gives power: a battery, a supply or a board.
    fn feeds(&self, i: usize) -> bool {
        self.def(&self.project.parts[i]).is_some_and(|d| {
            matches!(
                d.category,
                Category::Boards | Category::Power | Category::Chips
            )
        })
    }

    /// The pins of a part that current can flow between, group by group.
    fn paths(&self, p: &PlacedPart) -> Vec<Vec<usize>> {
        let nets = |pins: &[&str]| pins.iter().filter_map(|q| self.net(p, q)).collect();
        match p.kind.as_str() {
            "switch-dpdt" => vec![nets(&["1a", "ca", "2a"]), nets(&["1b", "cb", "2b"])],
            _ => {
                let all: Vec<&str> = self
                    .def(p)
                    .map(|d| d.pins.iter().map(|q| q.name.as_str()).collect())
                    .unwrap_or_default();
                vec![nets(&all)]
            }
        }
    }

    /// The nets that can be reached from a net without going through a part.
    fn reach(&self, from: usize, without: usize) -> Vec<bool> {
        let mut seen = vec![false; self.conn.nets.len()];
        seen[from] = true;
        let mut todo = vec![from];
        while let Some(n) = todo.pop() {
            for &i in &self.parts_on[n] {
                if i == without {
                    continue;
                }
                for group in self.paths(&self.project.parts[i]) {
                    if !group.contains(&n) {
                        continue;
                    }
                    for m in group {
                        if !std::mem::replace(&mut seen[m], true) {
                            todo.push(m);
                        }
                    }
                }
            }
        }
        seen
    }

    fn has_power(&self, net: usize) -> bool {
        self.parts_on[net].iter().any(|&i| self.feeds(i))
    }

    /// Something about a rail with parts on it that gets no power.
    fn dead_rail(&self, reached: &[bool]) -> Option<String> {
        let r = self.rails.iter().find(|r| {
            reached[r.net] && !self.parts_on[r.net].is_empty() && !self.has_power(r.net)
        })?;
        let name = |r: &Rail| {
            format!(
                "{} rail at the {}",
                if r.plus { "+" } else { "−" },
                if r.top { "top" } else { "bottom" }
            )
        };
        let other = self
            .rails
            .iter()
            .find(|o| o.plus == r.plus && o.net != r.net && self.has_power(o.net));
        Some(match other {
            Some(o) => format!(
                "The {} is not joined to the {}. Connect them with a wire.",
                name(r),
                name(o)
            ),
            None if r.plus => format!(
                "The {} gets no power. Connect it with a wire to 5V of the board or to + of the battery.",
                name(r)
            ),
            None => format!(
                "The {} is not connected. Join it with a wire to GND of the board or to − of the battery.",
                name(r)
            ),
        })
    }

    /// Why no current can flow through a part, if so.
    fn not_closed(&self, i: usize, common: &str) -> Option<String> {
        let p = &self.project.parts[i];
        let def = self.def(p)?;
        let name = project::label(self.project, p, def);
        let end = self.net(p, common)?;
        let others: Vec<(&str, usize)> = def
            .pins
            .iter()
            .filter_map(|q| Some((q.name.as_str(), self.net(p, &q.name)?)))
            .filter(|(_, n)| *n != end)
            .collect();
        let reached = self.reach(end, i);
        let powered = (0..reached.len()).any(|n| reached[n] && self.has_power(n));
        if powered && others.iter().any(|(_, n)| reached[*n]) {
            return None;
        }
        let mut all = reached;
        for (_, n) in &others {
            for (a, b) in all.iter_mut().zip(self.reach(*n, i)) {
                *a |= b;
            }
        }
        if let Some(t) = self.dead_rail(&all) {
            return Some(t);
        }
        // Seven-segment displays have two common pins.
        let alone = self.conn.nets[end]
            .pins
            .iter()
            .all(|q| q.split(':').next() == Some(p.id.as_str()));
        let used: Vec<&(&str, usize)> = others
            .iter()
            .filter(|(pin, _)| !self.open(p, pin))
            .collect();
        if alone && used.is_empty() {
            return Some(format!("{name} is not connected to anything yet."));
        }
        if alone {
            let pin = if common == "COM.1" {
                "common pin".to_string()
            } else {
                leg(&p.kind, common)
            };
            return Some(format!("The {pin} of {name} is not connected to anything."));
        }
        if used.is_empty() {
            return Some(match others.as_slice() {
                [(pin, _)] => format!(
                    "The {} of {name} is not connected to anything.",
                    leg(&p.kind, pin)
                ),
                _ => format!("Only the common pin of {name} is connected."),
            });
        }
        if !(0..self.project.parts.len()).any(|i| self.feeds(i)) {
            return Some(
                "There is no battery or board in this circuit, so no current can flow.".into(),
            );
        }
        Some(format!("{name} is not in a closed circuit. The current needs a way from + through {name} and back to − (GND)."))
    }

    /// A part whose legs are joined outside of it, so that it does nothing.
    fn bridged(&self, p: &PlacedPart, def: &PartDef) -> Option<String> {
        let (a, b) = match (p.kind.as_str(), def.pins.as_slice()) {
            ("push-button", _) => ("1a", "2a"),
            (_, [a, b]) if def.category != Category::Power => (a.name.as_str(), b.name.as_str()),
            _ => return None,
        };
        if self.net(p, a)? != self.net(p, b)? {
            return None;
        }
        let name = project::label(self.project, p, def);
        let row = |pin: &str| {
            let hole = self.conn.pin_holes.get(&format!("{}:{pin}", p.id))?;
            let id = hole.rsplit(':').next().unwrap_or(hole);
            // "a12": the number, and which half of the board.
            let half = match id.as_bytes().first()? {
                b'a'..=b'e' => 0,
                b'f'..=b'j' => 1,
                b'k'..=b'o' => 2,
                _ => 3,
            };
            let rail = id.len() > 2 && id.as_bytes()[1].is_ascii_alphabetic();
            let number = id.trim_start_matches(|c: char| c.is_ascii_alphabetic());
            Some(if rail {
                (4, id.get(..2)?.to_string())
            } else {
                (half, number.to_string())
            })
        };
        let same = matches!((row(a), row(b)), (Some(x), Some(y)) if x == y);
        Some(match p.kind.as_str() {
            _ if same => format!("The legs of {name} are in holes that are joined inside the breadboard, so it does nothing. Turn it, or put its legs in different columns."),
            "push-button" | "push-button-2pin" => format!("Both sides of {name} are joined by a wire, so it is always on."),
            _ => format!("Both legs of {name} are joined by a wire, so no current flows through it."),
        })
    }

    /// A push button that is wired only on one side: those two legs are always
    /// joined.
    fn one_side(&self, p: &PlacedPart, def: &PartDef) -> Option<String> {
        if p.kind != "push-button" {
            return None;
        }
        let (one, two) = (self.net(p, "1a")?, self.net(p, "2a")?);
        let alone = |n: usize| {
            self.conn.nets[n]
                .pins
                .iter()
                .all(|q| q.split(':').next() == Some(p.id.as_str()))
        };
        if one == two || alone(one) == alone(two) {
            return None;
        }
        let used = if alone(one) { two } else { one };
        if self.parts_on[used]
            .iter()
            .filter(|&&i| self.project.parts[i].id != p.id)
            .count()
            < 2
        {
            return None;
        }
        let name = project::label(self.project, p, def);
        let sides = if (p.rotation / 90.0).round() as i32 % 2 == 0 {
            "one on the left and one on the right"
        } else {
            "one at the top and one at the bottom"
        };
        Some(format!("{name} is wired only on one side, where its two legs are always joined, so it does nothing. Use {sides}."))
    }

    /// A module without power or signal.
    fn module(&self, p: &PlacedPart, def: &PartDef) -> Option<String> {
        if !matches!(
            def.category,
            Category::Displays | Category::Sensors | Category::Motion
        ) {
            return None;
        }
        let needed: Vec<&str> = def
            .pins
            .iter()
            .map(|q| q.name.as_str())
            .filter(|n| NEEDED.contains(n))
            .collect();
        let open: Vec<&str> = needed.iter().copied().filter(|n| self.open(p, n)).collect();
        let name = project::label(self.project, p, def);
        match open.as_slice() {
            [] => None,
            o if o.len() == needed.len() => {
                Some(format!("{name} is not connected to anything yet."))
            }
            [one] => Some(format!("The {one} pin of {name} is not connected.")),
            [first @ .., last] => Some(format!(
                "The pins {} and {last} of {name} are not connected.",
                first.join(", ")
            )),
        }
    }
}

/// The hints for a project. `conn` are its connections.
pub fn hints(project: &Project, conn: &Connections) -> Vec<Hint> {
    let c = Circuit::new(project, conn);
    let mut found: Vec<Hint> = Vec::new();
    for (i, p) in project.parts.iter().enumerate() {
        let Some(def) = c.def(p) else { continue };
        let bridged = c.bridged(p, def);
        let early = bridged.is_some();
        let text = bridged
            .or_else(|| c.one_side(p, def))
            .or_else(|| c.module(p, def))
            .or_else(|| load_pin(&p.kind).and_then(|pin| c.not_closed(i, pin)));
        if let Some(text) = text {
            if !found.iter().any(|h| h.text == text) {
                found.push(Hint {
                    part: p.id.clone(),
                    text,
                    early,
                });
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::breadboard::{BreadboardKind, BreadboardPlacement};
    use crate::project::{connections, Endpoint, Wire, FILE_FORMAT_VERSION};

    /// Parts at (x, y) round a half breadboard, and wires between holes ("a5") or
    /// pins ("led1:A").
    fn circuit(parts: &[(&str, &str, f32, f32, f32)], wires: &[(&str, &str)]) -> Project {
        let end = |t: &str| match t.split_once(':') {
            Some((part, pin)) => Endpoint::Pin {
                part: part.into(),
                pin: pin.into(),
            },
            None => Endpoint::Hole { hole: t.into() },
        };
        Project {
            format: FILE_FORMAT_VERSION,
            breadboard: BreadboardKind::None,
            breadboards: vec![BreadboardPlacement {
                id: "bb1".into(),
                kind: BreadboardKind::Half,
                x: 0.0,
                y: 0.0,
                locked: false,
            }],
            parts: parts
                .iter()
                .map(|&(id, kind, x, y, rotation)| PlacedPart {
                    id: id.into(),
                    kind: kind.into(),
                    x,
                    y,
                    rotation,
                    flip_h: false,
                    flip_v: false,
                    props: Default::default(),
                    legs: Default::default(),
                })
                .collect(),
            wires: wires
                .iter()
                .enumerate()
                .map(|(i, (a, b))| Wire {
                    id: format!("w{i}"),
                    from: end(a),
                    to: end(b),
                    color: "red".into(),
                    points: Vec::new(),
                    curved: false,
                })
                .collect(),
        }
    }

    fn texts(p: &Project) -> Vec<String> {
        hints(p, &connections(p))
            .into_iter()
            .map(|h| h.text)
            .collect()
    }

    const FAR: f32 = 2000.0;

    /// Battery, resistor and LED, all beside the breadboard.
    fn led_circuit(wires: &[(&str, &str)]) -> Vec<String> {
        texts(&circuit(
            &[
                ("battery1", "battery-9v", FAR, 0.0, 0.0),
                ("resistor1", "resistor", FAR, 300.0, 0.0),
                ("led1", "led", FAR, 600.0, 0.0),
            ],
            wires,
        ))
    }

    #[test]
    fn a_closed_circuit_needs_no_hint() {
        let t = led_circuit(&[
            ("battery1:+", "resistor1:1"),
            ("resistor1:2", "led1:A"),
            ("led1:K", "battery1:-"),
        ]);
        assert!(t.is_empty(), "{t:?}");
    }

    #[test]
    fn finds_what_is_not_connected() {
        let t = led_circuit(&[]);
        assert_eq!(t, ["LED 1 is not connected to anything yet."]);
        let t = led_circuit(&[("battery1:+", "resistor1:1"), ("resistor1:2", "led1:A")]);
        assert_eq!(
            t,
            ["The short leg (−) of LED 1 is not connected to anything."]
        );
        let t = led_circuit(&[("battery1:+", "resistor1:1"), ("led1:K", "battery1:-")]);
        assert_eq!(
            t,
            ["The long leg (+) of LED 1 is not connected to anything."]
        );
        // The resistor's other end is in the air.
        let t = led_circuit(&[("resistor1:2", "led1:A"), ("led1:K", "battery1:-")]);
        assert!(
            t[0].starts_with("LED 1 is not in a closed circuit"),
            "{t:?}"
        );
    }

    #[test]
    fn finds_rails_without_power() {
        let t = led_circuit(&[
            ("battery1:+", "tp1"),
            ("battery1:-", "tn1"),
            ("tp3", "resistor1:1"),
            ("resistor1:2", "led1:A"),
            ("led1:K", "bn3"),
        ]);
        assert_eq!(
            t,
            ["The − rail at the bottom is not joined to the − rail at the top. Connect them with a wire."]
        );
        let t = led_circuit(&[
            ("tp3", "resistor1:1"),
            ("resistor1:2", "led1:A"),
            ("led1:K", "battery1:-"),
        ]);
        assert!(
            t[0].starts_with("The + rail at the top gets no power."),
            "{t:?}"
        );
        let mut p = circuit(
            &[
                ("resistor1", "resistor", FAR, 0.0, 0.0),
                ("led1", "led", FAR, 300.0, 0.0),
            ],
            &[("resistor1:1", "led1:A"), ("resistor1:2", "led1:K")],
        );
        assert!(texts(&p)[0].starts_with("There is no battery"));
        p.parts.clear();
        assert!(texts(&p).is_empty());
    }

    #[test]
    fn finds_legs_in_one_column() {
        // Hole a5 is at (44, y): a resistor standing upright there has both legs in
        // the column's five holes only if they are 0.4 inch apart: a5 and e5.
        let board = Breadboards::new(&circuit(&[], &[]).breadboards);
        let (a, b) = (board.hole("a5").unwrap(), board.hole("e5").unwrap());
        assert_eq!((b.x - a.x, b.y - a.y), (0.0, 40.0));
        // A resistor is 40 x 10 with its legs at (0, 5) and (40, 5).
        let p = circuit(
            &[("resistor1", "resistor", a.x - 20.0, a.y + 15.0, 90.0)],
            &[],
        );
        let h = hints(&p, &connections(&p));
        assert_eq!(h.len(), 1, "{h:?}");
        assert!(h[0].early && h[0].text.contains("joined inside the breadboard"));
        let p = circuit(
            &[("led1", "led", FAR, 0.0, 0.0)],
            &[("led1:A", "a5"), ("led1:K", "e5")],
        );
        assert_eq!(
            texts(&p),
            ["Both legs of LED 1 are joined by a wire, so no current flows through it."]
        );
    }

    #[test]
    fn finds_a_button_wired_on_one_side() {
        let parts = [
            ("uno1", "arduino-uno", FAR, 0.0, 0.0),
            ("button1", "push-button", FAR, 600.0, 0.0),
        ];
        let p = circuit(
            &parts,
            &[("uno1:D2", "button1:1a"), ("button1:1b", "uno1:GND.1")],
        );
        assert!(texts(&p)[0].contains("wired only on one side"));
        let p = circuit(
            &parts,
            &[("uno1:D2", "button1:1a"), ("button1:2b", "uno1:GND.1")],
        );
        assert!(texts(&p).is_empty());
        let p = circuit(
            &parts,
            &[("uno1:D2", "button1:1a"), ("button1:2b", "button1:1b")],
        );
        assert!(texts(&p)[0].contains("always on"));
    }

    #[test]
    fn finds_a_module_without_ground() {
        let parts = [
            ("uno1", "arduino-uno", FAR, 0.0, 0.0),
            ("sonar1", "hc-sr04", FAR, 600.0, 0.0),
        ];
        let mut w = vec![
            ("uno1:5V", "sonar1:VCC"),
            ("uno1:D9", "sonar1:TRIG"),
            ("uno1:D10", "sonar1:ECHO"),
        ];
        let t = texts(&circuit(&parts, &w));
        assert_eq!(t.len(), 1);
        assert!(t[0].starts_with("The GND pin of ") && t[0].ends_with("is not connected."));
        w.pop();
        assert!(texts(&circuit(&parts, &w))[0].starts_with("The pins ECHO and GND of "));
        w.extend([("uno1:D10", "sonar1:ECHO"), ("uno1:GND.2", "sonar1:GND")]);
        assert!(texts(&circuit(&parts, &w)).is_empty());
    }

    #[test]
    fn examples_need_no_hints() {
        let mut wrong = Vec::new();
        for (name, p) in crate::examples::projects().expect("examples") {
            let h = texts(&p);
            if !h.is_empty() {
                wrong.push(format!("{name}: {h:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
    }
}
