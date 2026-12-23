//! Live circuit simulation (DC operating point).
//!
//! Every net becomes a node. Parts are turned into resistors, sources,
//! diodes (LEDs too) and transistors, and the node voltages are found with
//! Newton's method. The result says which LEDs light, which parts get too
//! much current, and the voltage on every pin.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::catalogue::{self, PartDef};
use crate::project::{self, PlacedPart, Project};

const VT: f64 = 0.025_85;
const GMIN: f64 = 1e-9;
const CLOSED: f64 = 0.05;
const MAX_ITER: usize = 500;

/// Things the student does while the simulation runs.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SimInput {
    /// Push buttons held down.
    #[serde(default)]
    pub pressed: Vec<String>,
    /// Parts already burnt earlier in this run; they stay broken.
    #[serde(default)]
    pub burnt: Vec<String>,
    /// Board pins driven by a running program, by `partId:pin`.
    #[serde(default)]
    pub drives: BTreeMap<String, PinDrive>,
}

/// A board pin driven by the program: a voltage behind a resistance
/// (about 25 Ω for an output, about 35 kΩ for the internal pull-up).
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinDrive {
    pub volts: f64,
    pub ohms: f64,
}

/// Small DC hobby motor: rated voltage and the voltage it needs to start.
const MOTOR_RATED: f64 = 6.0;
const MOTOR_START: f64 = 0.3;

/// What happens to one part.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PartState {
    /// Main current through the part, in amps (positive in the normal direction).
    pub current: f64,
    /// Voltage across the part, in volts.
    pub voltage: f64,
    /// How strongly it works: LED brightness, motor speed, buzzer volume (0 to 1).
    pub level: f64,
    /// Per channel levels: RGB LED (R, G, B) or 7-segment (A..G, DP).
    pub channels: Vec<f64>,
    /// Powered correctly (modules, boards).
    pub on: bool,
    /// Destroyed by too much current or voltage.
    pub burnt: bool,
    /// Gets hot (resistor over its power rating, battery short circuit).
    pub hot: bool,
    /// Turning direction for motors: 1 or -1.
    pub direction: i8,
    /// What a display shows (filled in by the running program).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<Screen>,
}

/// The picture on an I2C display.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Screen {
    /// LCD: 32 character codes (line 1, then line 2).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<u8>,
    /// LCD: the 8 custom characters, 8 rows of 5 dots each.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cgram: Vec<u8>,
    /// LCD: cell with the cursor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<u8>,
    /// LCD backlight, or OLED display on.
    pub light: bool,
    /// OLED: 64 rows of 128 pixels in base64, 16 bytes per row.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pixels: String,
    /// OLED contrast (0..255).
    pub contrast: u8,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SimResult {
    /// Voltage of each pin (`partId:pin`) against the circuit's ground.
    pub pins: BTreeMap<String, f64>,
    pub parts: BTreeMap<String, PartState>,
    /// Sentences for the student, for example a short circuit.
    pub warnings: Vec<String>,
    /// False if the solver could not settle (the result is then approximate).
    pub converged: bool,
}

type Node = Option<usize>;

#[derive(Debug, Clone, Copy)]
struct Junction {
    p: Node,
    n: Node,
    is: f64,
    nvt: f64,
    vcrit: f64,
    last: f64,
}

impl Junction {
    fn new(p: Node, n: Node, is: f64, nvt: f64) -> Self {
        let vcrit = nvt * (nvt / (std::f64::consts::SQRT_2 * is)).ln();
        Junction {
            p,
            n,
            is,
            nvt,
            vcrit,
            last: 0.0,
        }
    }

    /// Diode with forward voltage `vf` at `i_ref` amps, ideality `n`.
    fn diode(p: Node, n: Node, vf: f64, i_ref: f64, ideality: f64) -> Self {
        let nvt = ideality * VT;
        Junction::new(p, n, i_ref / (vf / nvt).exp(), nvt)
    }

    /// Limits big jumps in junction voltage so Newton's method stays stable.
    fn limit(&mut self, vnew: f64) -> f64 {
        let vold = self.last;
        let mut v = vnew;
        if v > self.vcrit && (v - vold).abs() > 2.0 * self.nvt {
            if vold > 0.0 {
                let arg = 1.0 + (v - vold) / self.nvt;
                v = if arg > 0.0 {
                    vold + self.nvt * arg.ln()
                } else {
                    self.vcrit
                };
            } else {
                v = self.nvt * (v / self.nvt).max(1e-12).ln();
            }
        }
        self.last = v;
        v
    }

    /// True if the last limit() changed the value, so the solution is not final yet.
    fn was_limited(&self, raw: f64) -> bool {
        (raw - self.last).abs() > 1e-9
    }

    fn current(&self, v: f64) -> (f64, f64) {
        let e = (v / self.nvt).min(80.0).exp();
        (self.is * (e - 1.0), self.is / self.nvt * e)
    }
}

#[derive(Debug, Clone, Copy)]
enum Elem {
    /// Conductance between two nodes.
    G {
        a: Node,
        b: Node,
        g: f64,
    },
    /// Voltage source with inner resistance (Norton form): `v` volts from n to p.
    Source {
        p: Node,
        n: Node,
        v: f64,
        r: f64,
    },
    Diode {
        j: usize,
    },
    /// Bipolar transistor. `pol` is 1 for NPN and -1 for PNP.
    Bjt {
        be: usize,
        bc: usize,
        c: Node,
        b: Node,
        e: Node,
        pol: f64,
    },
}

struct Circuit {
    nodes: usize,
    elems: Vec<Elem>,
    junctions: Vec<Junction>,
}

impl Circuit {
    fn r(&mut self, a: Node, b: Node, ohms: f64) {
        self.elems.push(Elem::G {
            a,
            b,
            g: 1.0 / ohms.max(1e-6),
        });
    }

    fn diode(&mut self, j: Junction) -> usize {
        self.junctions.push(j);
        let id = self.junctions.len() - 1;
        self.elems.push(Elem::Diode { j: id });
        id
    }

    fn solve(&mut self) -> (Vec<f64>, bool) {
        let n = self.nodes;
        let mut v = vec![0.0; n];
        if n == 0 {
            return (v, true);
        }
        let mut converged = false;
        for _ in 0..MAX_ITER {
            let mut a = vec![vec![0.0; n]; n];
            let mut rhs = vec![0.0; n];
            let mut limited = false;
            for (i, row) in a.iter_mut().enumerate() {
                row[i] += GMIN;
            }
            let volt = |v: &[f64], x: Node| x.map_or(0.0, |i| v[i]);
            let stamp_g = |a: &mut Vec<Vec<f64>>, p: Node, q: Node, g: f64| {
                if let Some(i) = p {
                    a[i][i] += g;
                }
                if let Some(j) = q {
                    a[j][j] += g;
                }
                if let (Some(i), Some(j)) = (p, q) {
                    a[i][j] -= g;
                    a[j][i] -= g;
                }
            };
            let inject = |rhs: &mut Vec<f64>, p: Node, q: Node, i: f64| {
                // Current `i` flows into node p and out of node q.
                if let Some(k) = p {
                    rhs[k] += i;
                }
                if let Some(k) = q {
                    rhs[k] -= i;
                }
            };
            for e in self.elems.clone() {
                match e {
                    Elem::G { a: p, b: q, g } => stamp_g(&mut a, p, q, g),
                    Elem::Source { p, n: q, v: vs, r } => {
                        stamp_g(&mut a, p, q, 1.0 / r);
                        inject(&mut rhs, p, q, vs / r);
                    }
                    Elem::Diode { j } => {
                        let jn = &mut self.junctions[j];
                        let raw = volt(&v, jn.p) - volt(&v, jn.n);
                        let vd = jn.limit(raw);
                        limited |= jn.was_limited(raw);
                        let (id, gd) = jn.current(vd);
                        let (p, q) = (jn.p, jn.n);
                        stamp_g(&mut a, p, q, gd);
                        // Linearised: id + gd (v - vd); the constant part is a source.
                        inject(&mut rhs, p, q, -(id - gd * vd));
                    }
                    Elem::Bjt {
                        be,
                        bc,
                        c,
                        b,
                        e,
                        pol,
                    } => {
                        // Junction voltages in the forward sense (base-emitter for
                        // NPN, emitter-base for PNP).
                        let vbe = {
                            let j = &mut self.junctions[be];
                            let raw = pol * (volt(&v, b) - volt(&v, e));
                            let x = j.limit(raw);
                            limited |= j.was_limited(raw);
                            x
                        };
                        let vbc = {
                            let j = &mut self.junctions[bc];
                            let raw = pol * (volt(&v, b) - volt(&v, c));
                            let x = j.limit(raw);
                            limited |= j.was_limited(raw);
                            x
                        };
                        let (i_f, gf) = self.junctions[be].current(vbe);
                        let (i_r, gr) = self.junctions[bc].current(vbc);
                        let (bf, br) = (100.0, 1.0);
                        // Currents flowing into the collector and base terminals.
                        let ic = i_f - i_r - i_r / br;
                        let ib = i_f / bf + i_r / br;
                        // d/d(vbe), d/d(vbc)
                        let dic = (gf, -gr - gr / br);
                        let dib = (gf / bf, gr / br);
                        let die = (-(dic.0 + dib.0), -(dic.1 + dib.1));
                        let ie = -(ic + ib);
                        let terms = [(c, ic, dic), (b, ib, dib), (e, ie, die)];
                        for (node, i0, (d_be, d_bc)) in terms {
                            let Some(k) = node else { continue };
                            // Device current leaving node k (into the terminal).
                            for (ctrl_p, ctrl_n, d) in [(b, e, d_be), (b, c, d_bc)] {
                                if let Some(x) = ctrl_p {
                                    a[k][x] += d;
                                }
                                if let Some(x) = ctrl_n {
                                    a[k][x] -= d;
                                }
                            }
                            // Terminal currents flip sign for PNP; the slopes
                            // against (vb - ve) and (vb - vc) do not.
                            rhs[k] -= pol * i0 - d_be * pol * vbe - d_bc * pol * vbc;
                        }
                    }
                }
            }
            let Some(next) = gauss(a, rhs) else {
                break;
            };
            let delta = next
                .iter()
                .zip(&v)
                .map(|(x, y)| (x - y).abs())
                .fold(0.0, f64::max);
            v = next;
            if delta < 1e-7 && !limited {
                converged = true;
                break;
            }
        }
        (v, converged)
    }
}

/// Solves `a x = b` with partial pivoting. None if the matrix is singular.
fn gauss(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for col in 0..n {
        let piv = (col..n).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[piv][col].abs() < 1e-30 {
            return None;
        }
        a.swap(col, piv);
        b.swap(col, piv);
        for row in col + 1..n {
            let f = a[row][col] / a[col][col];
            if f == 0.0 {
                continue;
            }
            let (top, bottom) = a.split_at_mut(row);
            for (x, y) in bottom[0][col..].iter_mut().zip(&top[col][col..]) {
                *x -= f * y;
            }
            b[row] -= f * b[col];
        }
    }
    let mut x = vec![0.0; n];
    for row in (0..n).rev() {
        let s: f64 = (row + 1..n).map(|k| a[row][k] * x[k]).sum();
        x[row] = (b[row] - s) / a[row][row];
    }
    Some(x)
}

/// LED forward voltage at 20 mA for each colour.
fn led_vf(color: &str) -> f64 {
    match color {
        "yellow" | "amber" => 2.0,
        "green" => 2.1,
        "blue" | "white" => 3.0,
        _ => 1.9,
    }
}

/// LED brightness from current: dim at 50 uA, full at 10 mA.
fn brightness(i: f64) -> f64 {
    if i <= 5e-5 {
        return 0.0;
    }
    ((i.log10() - (5e-5f64).log10()) / ((1e-2f64).log10() - (5e-5f64).log10())).clamp(0.05, 1.0)
}

const LED_MAX: f64 = 0.04;

fn prop<'a>(p: &'a PlacedPart, name: &str, default: &'a str) -> &'a str {
    p.props.get(name).map(String::as_str).unwrap_or(default)
}

fn num(p: &PlacedPart, name: &str, default: f64) -> f64 {
    p.props
        .get(name)
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(default)
}

/// What a part was turned into, so its results can be read back.
enum Probe {
    None,
    Resistor {
        a: Node,
        b: Node,
        ohms: f64,
        watts: f64,
    },
    Led {
        j: usize,
        a: Node,
        k: Node,
    },
    Leds {
        js: Vec<(usize, Node, Node)>,
    },
    Diode {
        j: usize,
        a: Node,
        k: Node,
    },
    Source {
        p: Node,
        n: Node,
        v: f64,
        r: f64,
        max: f64,
        what: &'static str,
    },
    /// Bench supply: holds its voltage until the current limit, then holds
    /// the current instead (constant-current mode).
    Supply {
        p: Node,
        n: Node,
        v: f64,
        limit: f64,
        elem: usize,
    },
    Load {
        vcc: Node,
        gnd: Node,
        min: f64,
        max: f64,
    },
    /// Parallel 16x2 LCD: powered like a load, with a backlight LED behind
    /// its on-board 100 Ω resistor.
    Lcd {
        vcc: Node,
        gnd: Node,
        j: usize,
        a: Node,
        k: Node,
    },
    Motor {
        a: Node,
        b: Node,
        ohms: f64,
    },
    Buzzer {
        j: usize,
        a: Node,
        k: Node,
    },
    /// IR obstacle module: OUT pulled up to VCC, pulled low when an object is near.
    Ir {
        vcc: Node,
        gnd: Node,
        detected: bool,
    },
    Relay {
        vcc: Node,
        gnd: Node,
        input: Node,
    },
    Npn {
        c: Node,
        e: Node,
        be: usize,
    },
    Switch {
        a: Node,
        b: Node,
        closed: bool,
    },
}

pub fn simulate(project: &Project, input: &SimInput) -> SimResult {
    let conn = project::connections(project);
    let defs: HashMap<&str, PartDef> = catalogue::catalogue()
        .into_iter()
        .map(|d| (d.kind, d))
        .collect();

    // One node per net; the ground net is left out of the matrix (None).
    let mut net_of: HashMap<&str, usize> = HashMap::new();
    for (i, net) in conn.nets.iter().enumerate() {
        for p in &net.pins {
            net_of.insert(p.as_str(), i);
        }
    }
    let ground_net = find_ground(project, &defs, &net_of);
    let mut index: HashMap<usize, usize> = HashMap::new();
    for i in 0..conn.nets.len() {
        if Some(i) != ground_net {
            let next = index.len();
            index.insert(i, next);
        }
    }
    let node = |part: &str, pin: &str| -> Node {
        let net = *net_of.get(format!("{part}:{pin}").as_str())?;
        index.get(&net).copied()
    };

    let mut c = Circuit {
        nodes: index.len(),
        elems: Vec::new(),
        junctions: Vec::new(),
    };
    let mut probes: Vec<(String, Probe)> = Vec::new();
    let pressed = |id: &str| input.pressed.iter().any(|p| p == id);
    let burnt = |id: &str| input.burnt.iter().any(|p| p == id);

    for p in &project.parts {
        let Some(def) = defs.get(p.kind.as_str()) else {
            continue;
        };
        let n = |pin: &str| node(&p.id, pin);
        let probe = match p.kind.as_str() {
            kind if cell(kind).is_some() => {
                let Some((volts, r, max, what)) = cell(kind) else {
                    continue;
                };
                let (pp, nn) = (n("+"), n("-"));
                let v = if kind == "battery-9v" {
                    num(p, "volts", volts)
                } else {
                    volts
                };
                c.elems.push(Elem::Source { p: pp, n: nn, v, r });
                Probe::Source {
                    p: pp,
                    n: nn,
                    v,
                    r,
                    max,
                    what,
                }
            }
            "dc-supply" => {
                let (pp, nn) = (n("+"), n("-"));
                let v = num(p, "volts", SUPPLY_VOLTS).clamp(0.0, SUPPLY_MAX_VOLTS);
                let limit = num(p, "current", SUPPLY_AMPS).clamp(0.001, SUPPLY_MAX_AMPS);
                c.elems.push(Elem::Source {
                    p: pp,
                    n: nn,
                    v,
                    r: SUPPLY_R,
                });
                Probe::Supply {
                    p: pp,
                    n: nn,
                    v,
                    limit,
                    elem: c.elems.len() - 1,
                }
            }
            "resistor" => {
                let ohms = num(p, "ohms", 220.0).max(0.01);
                let (a, b) = (n("1"), n("2"));
                c.r(a, b, ohms);
                Probe::Resistor {
                    a,
                    b,
                    ohms,
                    watts: 0.25,
                }
            }
            "potentiometer" => {
                let total = num(p, "ohms", 10_000.0).max(10.0);
                let pos = num(p, "position", 50.0).clamp(0.0, 100.0) / 100.0;
                c.r(n("1"), n("wiper"), total * pos + 1.0);
                c.r(n("wiper"), n("2"), total * (1.0 - pos) + 1.0);
                Probe::Resistor {
                    a: n("1"),
                    b: n("2"),
                    ohms: total + 2.0,
                    watts: 0.5,
                }
            }
            "thermistor" => {
                // NTC 10 kΩ at 25 °C, B = 3950.
                let t = num(p, "temp", 25.0).clamp(-20.0, 150.0) + 273.15;
                let ohms = 10_000.0 * (3950.0 * (1.0 / t - 1.0 / 298.15)).exp();
                c.r(n("1"), n("2"), ohms);
                Probe::Resistor {
                    a: n("1"),
                    b: n("2"),
                    ohms,
                    watts: 0.1,
                }
            }
            "ldr" => {
                let light = num(p, "light", 50.0).clamp(0.0, 100.0);
                let ohms = 10f64.powf(6.0 - 3.3 * light / 100.0);
                c.r(n("1"), n("2"), ohms);
                Probe::Resistor {
                    a: n("1"),
                    b: n("2"),
                    ohms,
                    watts: 0.1,
                }
            }
            "capacitor" => Probe::Resistor {
                a: n("+"),
                b: n("-"),
                ohms: f64::INFINITY,
                watts: f64::INFINITY,
            },
            "diode" => {
                let (a, k) = (n("A"), n("K"));
                if burnt(&p.id) {
                    Probe::None
                } else {
                    let j = c.diode(Junction::diode(a, k, 0.7, 0.01, 1.75));
                    Probe::Diode { j, a, k }
                }
            }
            "led" | "rgb-led-2pin" => {
                let (a, k) = (n("A"), n("K"));
                if burnt(&p.id) {
                    Probe::None
                } else {
                    let vf = if p.kind == "led" {
                        led_vf(prop(p, "color", "red"))
                    } else {
                        3.0
                    };
                    let j = c.diode(Junction::diode(a, k, vf, 0.02, 2.0));
                    Probe::Led { j, a, k }
                }
            }
            "rgb-led" if !burnt(&p.id) => {
                let k = n("K");
                let mut js = Vec::new();
                for (pin, vf) in [("R", 1.9), ("G", 3.0), ("B", 3.0)] {
                    let a = n(pin);
                    js.push((c.diode(Junction::diode(a, k, vf, 0.02, 2.0)), a, k));
                }
                Probe::Leds { js }
            }
            "seven-segment" | "seven-segment-ca" if !burnt(&p.id) => {
                // Common cathode: each segment pin is an anode. Common anode:
                // each segment pin is a cathode.
                let com = n("COM.1");
                let anode = p.kind == "seven-segment-ca";
                let mut js = Vec::new();
                for pin in ["A", "B", "C", "D", "E", "F", "G", "DP"] {
                    let (a, k) = if anode { (com, n(pin)) } else { (n(pin), com) };
                    js.push((c.diode(Junction::diode(a, k, 1.9, 0.02, 2.0)), a, k));
                }
                Probe::Leds { js }
            }
            "push-button" | "push-button-2pin" => {
                let (a, b) = if p.kind == "push-button" {
                    (n("1a"), n("2a"))
                } else {
                    (n("1"), n("2"))
                };
                let closed = pressed(&p.id);
                if closed {
                    c.r(a, b, CLOSED);
                }
                Probe::Switch { a, b, closed }
            }
            "slide-switch" | "switch-spdt" => {
                let on = prop(p, "on", "0") == "1";
                let (a, b) = (n("common"), if on { n("2") } else { n("1") });
                c.r(a, b, CLOSED);
                Probe::Switch { a, b, closed: true }
            }
            "switch-spst" => {
                let closed = prop(p, "on", "0") == "1";
                let (a, b) = (n("1"), n("2"));
                if closed {
                    c.r(a, b, CLOSED);
                }
                Probe::Switch { a, b, closed }
            }
            "switch-dpdt" => {
                let on = prop(p, "on", "0") == "1";
                let side = if on { "2" } else { "1" };
                let (a, b) = (n("ca"), n(&format!("{side}a")));
                c.r(a, b, CLOSED);
                c.r(n("cb"), n(&format!("{side}b")), CLOSED);
                Probe::Switch { a, b, closed: true }
            }
            "buzzer" => {
                let (a, k) = (n("+"), n("-"));
                // Active buzzer: polarised, about 25 mA at 5 V.
                let mid = c.nodes;
                c.nodes += 1;
                let j = c.diode(Junction::diode(a, Some(mid), 0.9, 0.02, 2.0));
                c.r(Some(mid), k, 150.0);
                Probe::Buzzer { j, a, k }
            }
            "dc-motor" => {
                let (a, b) = (n("1"), n("2"));
                c.r(a, b, 15.0);
                Probe::Motor { a, b, ohms: 15.0 }
            }
            "npn" | "pnp" => {
                let (cc, b, e) = (n("C"), n("B"), n("E"));
                let pnp = p.kind == "pnp";
                // Junctions point from p to n side: base to emitter for NPN,
                // emitter to base for PNP.
                let (jb, je, jc) = if pnp { (e, b, cc) } else { (b, e, b) };
                c.junctions.push(Junction::new(jb, je, 1e-14, VT));
                let be = c.junctions.len() - 1;
                let (cp, cn) = if pnp { (jc, b) } else { (b, cc) };
                c.junctions.push(Junction::new(cp, cn, 1e-14, VT));
                let bc = c.junctions.len() - 1;
                c.elems.push(Elem::Bjt {
                    be,
                    bc,
                    c: cc,
                    b,
                    e,
                    pol: if pnp { -1.0 } else { 1.0 },
                });
                Probe::Npn { c: cc, e, be }
            }
            "relay" => {
                let (vcc, gnd, inp) = (n("VCC"), n("GND"), n("IN"));
                c.r(vcc, gnd, 1000.0);
                // The IN pin has a pull-up to VCC through the module's LED.
                c.r(vcc, inp, 10_000.0);
                Probe::Relay {
                    vcc,
                    gnd,
                    input: inp,
                }
            }
            "ir-sensor" => {
                let (vcc, gnd, out) = (n("VCC"), n("GND"), n("OUT"));
                // The module draws about 20 mA; its comparator output has a
                // 10 kΩ pull-up and pulls OUT low when an object is in range.
                c.r(vcc, gnd, 250.0);
                c.r(vcc, out, 10_000.0);
                let distance = num(p, "distance", 20.0);
                let range = num(p, "range", 10.0);
                let detected = distance <= range && !burnt(&p.id);
                if detected {
                    c.r(out, gnd, 50.0);
                }
                Probe::Ir { vcc, gnd, detected }
            }
            "pir" => {
                // HC-SR501: OUT goes high (to about VCC) while it sees motion.
                let (vcc, gnd, out) = (n("VCC"), n("GND"), n("OUT"));
                c.r(vcc, gnd, 1000.0);
                c.r(out, gnd, 10_000.0);
                if p.props.get("motion").is_some_and(|m| m == "1") && !burnt(&p.id) {
                    c.r(vcc, out, 50.0);
                }
                Probe::Load {
                    vcc,
                    gnd,
                    min: 4.5,
                    max: 20.0,
                }
            }
            "74hc595" => {
                // Outputs Q0..Q7 are driven by the running program (see run.rs).
                board_drives(&mut c, p, def, &input.drives, &node);
                let (vcc, gnd) = (n("VCC"), n("GND"));
                c.r(vcc, gnd, 1000.0);
                Probe::Load {
                    vcc,
                    gnd,
                    min: 2.0,
                    max: 6.0,
                }
            }
            "at89c51" | "at89c52" | "at89s51" | "at89s52" => {
                // Port pins are driven by the running program (see run.rs).
                board_drives(&mut c, p, def, &input.drives, &node);
                let (vcc, gnd) = (n("VCC"), n("GND"));
                // About 15 mA supply current, and RST's internal pull-down.
                c.r(vcc, gnd, 330.0);
                c.r(n("RST"), gnd, 50_000.0);
                Probe::Load {
                    vcc,
                    gnd,
                    min: 4.0,
                    max: 6.6,
                }
            }
            "atmega8" | "atmega16" | "atmega32" | "atmega128" => {
                // Port pins are driven by the running program (see run.rs).
                board_drives(&mut c, p, def, &input.drives, &node);
                let pin = |base: &str| first_pin(def, base).unwrap_or_default();
                let (vcc, gnd) = (n(&pin("VCC")), n(&pin("GND")));
                // About 10 mA supply current, and RESET's internal pull-up.
                c.r(vcc, gnd, 500.0);
                c.r(n("RESET"), vcc, 50_000.0);
                Probe::Load {
                    vcc,
                    gnd,
                    min: 2.7,
                    max: 6.0,
                }
            }
            "lcd-16x2" => {
                let (vcc, gnd) = (n("VDD"), n("VSS"));
                c.r(vcc, gnd, 2000.0);
                let mid = Some(c.nodes);
                c.nodes += 1;
                c.r(n("A"), mid, 100.0);
                let (a, k) = (mid, n("K"));
                let j = c.diode(Junction::diode(a, k, 3.0, 0.02, 2.0));
                Probe::Lcd { vcc, gnd, j, a, k }
            }
            "lcd-i2c" | "oled-ssd1306" | "hc-sr04" | "dht11" => {
                let (vcc, gnd) = (n("VCC"), n("GND"));
                c.r(vcc, gnd, 1000.0);
                let min = if p.kind == "oled-ssd1306" || p.kind == "74hc595" {
                    2.0
                } else {
                    3.0
                };
                Probe::Load {
                    vcc,
                    gnd,
                    min,
                    max: 6.0,
                }
            }
            "servo" => {
                let (vcc, gnd) = (n("V+"), n("GND"));
                c.r(vcc, gnd, 500.0);
                Probe::Load {
                    vcc,
                    gnd,
                    min: 4.0,
                    max: 7.0,
                }
            }
            _ if def.category == catalogue::Category::Boards => {
                board_supplies(&mut c, p, def, &node);
                board_drives(&mut c, p, def, &input.drives, &node);
                Probe::None
            }
            _ => Probe::None,
        };
        probes.push((p.id.clone(), probe));
    }

    let (mut v, mut converged) = c.solve();
    // A bench supply asked for more than its limit switches to constant
    // current: a stiff current source of `limit` amps, then solve again.
    for _ in 0..3 {
        let mut changed = false;
        for (_, probe) in &probes {
            let Probe::Supply {
                p, n, limit, elem, ..
            } = *probe
            else {
                continue;
            };
            let Some(Elem::Source { v: ev, r, .. }) = c.elems.get(elem).copied() else {
                continue;
            };
            if r != SUPPLY_R {
                continue;
            }
            let at = |x: Node| x.map_or(0.0, |i| v.get(i).copied().unwrap_or(0.0));
            if (ev - (at(p) - at(n))) / r > limit {
                c.elems[elem] = Elem::Source {
                    p,
                    n,
                    v: limit * SUPPLY_CC_R,
                    r: SUPPLY_CC_R,
                };
                changed = true;
            }
        }
        if !changed {
            break;
        }
        (v, converged) = c.solve();
    }
    let volt = |x: Node| x.map_or(0.0, |i| v.get(i).copied().unwrap_or(0.0));
    let label = |id: &str| -> String {
        project
            .parts
            .iter()
            .find(|p| p.id == id)
            .and_then(|p| defs.get(p.kind.as_str()).map(|d| (p, d)))
            .map(|(p, d)| {
                // The number at the end of the id: "9v1" is part 1.
                let digits = p.id.len()
                    - p.id
                        .chars()
                        .rev()
                        .take_while(|ch| ch.is_ascii_digit())
                        .count();
                let n = &p.id[digits..];
                if d.category == catalogue::Category::Boards {
                    d.name.to_string()
                } else {
                    format!("{} {n}", d.name)
                }
            })
            .unwrap_or_else(|| id.to_string())
    };

    let mut result = SimResult {
        converged,
        ..Default::default()
    };
    for p in &project.parts {
        let Some(def) = defs.get(p.kind.as_str()) else {
            continue;
        };
        for pin in &def.pins {
            let k = format!("{}:{}", p.id, pin.name);
            result.pins.insert(k, volt(node(&p.id, &pin.name)));
        }
    }

    for (id, probe) in probes {
        let mut s = PartState {
            burnt: burnt(&id),
            ..Default::default()
        };
        let name = label(&id);
        match probe {
            Probe::None => {}
            Probe::Resistor { a, b, ohms, watts } => {
                s.voltage = volt(a) - volt(b);
                s.current = if ohms.is_finite() {
                    s.voltage / ohms
                } else {
                    0.0
                };
                let w = s.voltage * s.current;
                if w > watts {
                    s.hot = true;
                    s.level = (w / watts / 4.0).min(1.0);
                    result.warnings.push(format!(
                        "{name} is getting hot: {} W, more than its {} W rating.",
                        round(w, 2),
                        watts
                    ));
                }
            }
            Probe::Led { j, a, k } | Probe::Diode { j, a, k } => {
                s.voltage = volt(a) - volt(k);
                s.current = c.junctions[j].current(s.voltage).0;
                let is_led = matches!(probe_kind(project, &id), "led" | "rgb-led-2pin");
                if is_led {
                    s.level = brightness(s.current);
                    s.on = s.level > 0.0;
                }
                let max = if is_led { LED_MAX } else { 1.0 };
                if s.current > max {
                    s.burnt = true;
                    s.level = 0.0;
                    s.on = false;
                    result.warnings.push(format!(
                        "{name} burnt out: {} mA is far more than it can take. Add a resistor (220 \u{3a9} is a good start).",
                        round(s.current * 1000.0, 0)
                    ));
                }
            }
            Probe::Leds { js } => {
                let mut total = 0.0;
                for (j, a, k) in js {
                    let i = c.junctions[j].current(volt(a) - volt(k)).0;
                    total += i;
                    s.channels.push(brightness(i));
                    if i > LED_MAX {
                        s.burnt = true;
                    }
                }
                s.current = total;
                s.on = s.channels.iter().any(|l| *l > 0.0);
                if s.burnt {
                    s.channels.iter_mut().for_each(|l| *l = 0.0);
                    s.on = false;
                    result.warnings.push(format!(
                        "{name} burnt out: too much current. Use a resistor on each LED pin."
                    ));
                }
            }
            Probe::Source {
                p,
                n,
                v: vs,
                r,
                max,
                what,
            } => {
                s.voltage = volt(p) - volt(n);
                s.current = (vs - s.voltage) / r;
                s.on = true;
                if s.current > max {
                    s.hot = true;
                    // A short pulls the voltage right down; a heavy load only a little.
                    result.warnings.push(if s.voltage < vs * 0.5 {
                        format!(
                            "Short circuit! {name} is supplying {} A. Check for a wire going straight from + to \u{2212}.",
                            round(s.current, 1)
                        )
                    } else {
                        format!(
                            "{name} is overloaded: it is supplying {} A, but a {what} like this can give only about {} A.",
                            round(s.current, 1),
                            round(max, 1)
                        )
                    });
                }
            }
            Probe::Supply {
                p,
                n,
                v: vs,
                limit,
                elem,
            } => {
                s.voltage = volt(p) - volt(n);
                s.on = true;
                let cc =
                    matches!(c.elems.get(elem), Some(Elem::Source { r, .. }) if *r != SUPPLY_R);
                s.current = if cc {
                    limit - s.voltage / SUPPLY_CC_R
                } else {
                    (vs - s.voltage) / SUPPLY_R
                };
                // level 1 lights the CC lamp: the supply is holding its current limit.
                s.level = if cc { 1.0 } else { 0.0 };
            }
            Probe::Load { vcc, gnd, min, max } => {
                s.voltage = volt(vcc) - volt(gnd);
                s.current = s.voltage / 1000.0;
                if s.voltage > max {
                    s.burnt = true;
                    result.warnings.push(format!(
                        "{name} got {} V, more than it can take ({max} V). It is damaged.",
                        round(s.voltage, 1)
                    ));
                } else if s.voltage < -0.5 {
                    result.warnings.push(format!(
                        "{name} is connected the wrong way round (VCC and GND swapped)."
                    ));
                }
                s.on = !s.burnt && s.voltage >= min;
                s.level = if s.on { 1.0 } else { 0.0 };
            }
            Probe::Lcd { vcc, gnd, j, a, k } => {
                s.voltage = volt(vcc) - volt(gnd);
                s.current = s.voltage / 2000.0;
                if s.voltage > 6.0 {
                    s.burnt = true;
                    result.warnings.push(format!(
                        "{name} got {} V, more than it can take (6 V). It is damaged.",
                        round(s.voltage, 1)
                    ));
                }
                s.on = !s.burnt && s.voltage >= 3.0;
                let led = c.junctions[j].current(volt(a) - volt(k)).0;
                s.level = brightness(led);
            }
            Probe::Motor { a, b, ohms } => {
                s.voltage = volt(a) - volt(b);
                s.current = s.voltage / ohms;
                // Speed grows with the voltage: level 1 is the rated 6 V
                // (about 9000 rpm without load); it starts at about 0.3 V.
                let v = s.voltage.abs();
                s.level = ((v - MOTOR_START) / MOTOR_RATED).clamp(0.0, 3.0);
                s.on = s.level > 0.0;
                s.direction = if s.voltage >= 0.0 { 1 } else { -1 };
                if v > 3.0 * MOTOR_RATED {
                    s.burnt = true;
                    s.on = false;
                    s.level = 0.0;
                    result.warnings.push(format!(
                        "{name} burnt out: {} V is far above its 6 V rating.",
                        round(v, 1)
                    ));
                } else if v > 1.5 * MOTOR_RATED {
                    s.hot = true;
                    result.warnings.push(format!(
                        "{name} is running at {} V, above its 6 V rating: it gets hot.",
                        round(v, 1)
                    ));
                }
            }
            Probe::Buzzer { j, a, k } => {
                s.voltage = volt(a) - volt(k);
                s.current = c.junctions[j].current(c.junctions[j].last).0.max(0.0);
                s.on = s.current > 0.004;
                s.level = (s.current / 0.03).clamp(0.0, 1.0);
            }
            Probe::Ir { vcc, gnd, detected } => {
                s.voltage = volt(vcc) - volt(gnd);
                let powered = s.voltage > 3.0;
                // Power light, and the obstacle light while something is near.
                s.level = if powered { 1.0 } else { 0.0 };
                s.on = powered && detected;
            }
            Probe::Relay { vcc, gnd, input } => {
                s.voltage = volt(vcc) - volt(gnd);
                let powered = s.voltage > 4.0;
                s.on = powered && volt(input) - volt(gnd) < 1.5;
                s.level = if powered { 1.0 } else { 0.0 };
            }
            Probe::Npn { c: cc, e, be } => {
                s.voltage = volt(cc) - volt(e);
                let i_f = c.junctions[be].current(c.junctions[be].last).0;
                s.current = i_f.max(0.0);
                s.on = s.current > 1e-4;
                s.level = (s.current / 0.05).clamp(0.0, 1.0);
            }
            Probe::Switch { a, b, closed } => {
                s.voltage = volt(a) - volt(b);
                s.current = if closed { s.voltage / CLOSED } else { 0.0 };
                s.on = closed;
            }
        }
        result.parts.insert(id, s);
    }

    // Board supply pins.
    for p in &project.parts {
        let Some(def) = defs.get(p.kind.as_str()) else {
            continue;
        };
        if def.category != catalogue::Category::Boards {
            continue;
        }
        let gnd = first_pin(def, "GND").and_then(|g| node(&p.id, &g));
        let mut state = PartState {
            on: true,
            level: 1.0,
            ..Default::default()
        };
        for (pin, volts, r, max) in supply_pins(def) {
            let vp = volt(node(&p.id, &pin));
            let i = (volts - (vp - volt(gnd))) / r;
            state.current += i.max(0.0);
            if i > max {
                state.hot = true;
                result.warnings.push(format!(
                    "Too much current from the {} {} pin: {} mA (safe: {} mA). Check for a short circuit.",
                    def.name,
                    pin.split('.').next().unwrap_or(&pin),
                    round(i * 1000.0, 0),
                    round(max * 1000.0, 0)
                ));
            }
        }
        // Program-driven output pins: an Arduino pin gives at most about 40 mA.
        for pin in &def.pins {
            let key = format!("{}:{}", p.id, pin.name);
            let Some(d) = input.drives.get(&key) else {
                continue;
            };
            if d.ohms > 1000.0 {
                continue;
            }
            let vp = volt(node(&p.id, &pin.name)) - volt(gnd);
            let i = ((d.volts - vp) / d.ohms).abs();
            if i > 0.04 {
                state.hot = true;
                result.warnings.push(format!(
                    "Pin {} of the {} gives {} mA, more than the safe 40 mA. Add a resistor.",
                    pin.name,
                    def.name,
                    round(i * 1000.0, 0)
                ));
            }
        }
        result.parts.insert(p.id.clone(), state);
    }

    // The same warning once is enough.
    result.warnings.dedup();
    result
}

fn round(v: f64, places: i32) -> f64 {
    let m = 10f64.powi(places);
    (v * m).round() / m
}

fn first_pin(def: &PartDef, base: &str) -> Option<String> {
    def.pins
        .iter()
        .find(|p| p.name == base || p.name.starts_with(&format!("{base}.")))
        .map(|p| p.name.clone())
}

/// (pin, volts, inner resistance, safe current) for each power output of a board
/// powered from USB.
fn supply_pins(def: &PartDef) -> Vec<(String, f64, f64, f64)> {
    let mut v = Vec::new();
    for p in &def.pins {
        let base = p.name.split('.').next().unwrap_or("");
        let spec = match (def.kind, base) {
            ("pico-w", "3V3") => Some((3.3, 0.3, 0.3)),
            ("pico-w", "VBUS") => Some((5.0, 0.2, 0.5)),
            ("pico-w", "VSYS") => Some((4.7, 0.3, 0.5)),
            (_, "5V") => Some((5.0, 0.1, 0.5)),
            (_, "3V3") => Some((3.3, 0.5, 0.15)),
            ("esp32-devkit" | "esp8266-nodemcu", "VIN") => Some((4.7, 0.3, 0.5)),
            _ => None,
        };
        // Pins joined inside the board (the Mega's three 5V pins) share one supply.
        let joined = def.kind == "arduino-mega"
            && def.joined.iter().any(|g| {
                g.contains(&p.name.as_str())
                    && v.iter()
                        .any(|x: &(String, f64, f64, f64)| g.contains(&x.0.as_str()))
            });
        if let (Some((volts, r, max)), false) = (spec, joined) {
            v.push((p.name.clone(), volts, r, max));
        }
    }
    v
}

fn board_supplies(
    c: &mut Circuit,
    p: &PlacedPart,
    def: &PartDef,
    node: &dyn Fn(&str, &str) -> Node,
) {
    let gnds: Vec<String> = def
        .pins
        .iter()
        .filter(|q| q.name == "GND" || q.name.starts_with("GND."))
        .map(|q| q.name.clone())
        .collect();
    let Some(g0) = gnds.first() else {
        return;
    };
    let gnd = node(&p.id, g0);
    for g in gnds.iter().skip(1) {
        c.r(gnd, node(&p.id, g), 0.001);
    }
    for (pin, volts, r, _) in supply_pins(def) {
        c.elems.push(Elem::Source {
            p: node(&p.id, &pin),
            n: gnd,
            v: volts,
            r,
        });
    }
}

/// Pins driven by the board's program.
fn board_drives(
    c: &mut Circuit,
    p: &PlacedPart,
    def: &PartDef,
    drives: &BTreeMap<String, PinDrive>,
    node: &dyn Fn(&str, &str) -> Node,
) {
    let Some(g0) = first_pin(def, "GND") else {
        return;
    };
    let gnd = node(&p.id, &g0);
    for pin in &def.pins {
        if let Some(d) = drives.get(&format!("{}:{}", p.id, pin.name)) {
            c.elems.push(Elem::Source {
                p: node(&p.id, &pin.name),
                n: gnd,
                v: d.volts,
                r: d.ohms,
            });
        }
    }
}

/// The kind of the part with this id ("" when it is not found).
fn probe_kind<'a>(project: &'a Project, id: &str) -> &'a str {
    project
        .parts
        .iter()
        .find(|p| p.id == id)
        .map_or("", |p| p.kind.as_str())
}

/// Batteries and cells: (volts, inner resistance, safe current, what to call it).
fn cell(kind: &str) -> Option<(f64, f64, f64, &'static str)> {
    Some(match kind {
        "battery-9v" => (9.0, 1.5, 1.0, "battery"),
        "cell-aa" => (1.5, 0.2, 2.0, "cell"),
        // 2500 mAh cell; about 2C (5 A) is its safe limit.
        "cell-18650" => (3.7, 0.05, 5.0, "cell"),
        "power-bank-5v" => (5.0, 0.15, 2.1, "power bank"),
        _ => return None,
    })
}

const SUPPLY_VOLTS: f64 = 5.0;
const SUPPLY_AMPS: f64 = 1.0;
const SUPPLY_MAX_VOLTS: f64 = 30.0;
const SUPPLY_MAX_AMPS: f64 = 5.0;
const SUPPLY_R: f64 = 0.01;
const SUPPLY_CC_R: f64 = 1.0e5;

/// Ground: the net of the first board GND pin, otherwise the first battery minus.
fn find_ground(
    project: &Project,
    defs: &HashMap<&str, PartDef>,
    net_of: &HashMap<&str, usize>,
) -> Option<usize> {
    for p in &project.parts {
        let Some(def) = defs.get(p.kind.as_str()) else {
            continue;
        };
        if def.category == catalogue::Category::Boards {
            if let Some(g) = first_pin(def, "GND") {
                if let Some(&n) = net_of.get(format!("{}:{g}", p.id).as_str()) {
                    return Some(n);
                }
            }
        }
    }
    project
        .parts
        .iter()
        .find(|p| cell(&p.kind).is_some() || p.kind == "dc-supply")
        .and_then(|p| net_of.get(format!("{}:-", p.id).as_str()).copied())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::breadboard::BreadboardKind;
    use crate::project::{Endpoint, Wire};

    fn part(id: &str, kind: &str, props: &[(&str, &str)]) -> PlacedPart {
        PlacedPart {
            id: id.into(),
            kind: kind.into(),
            x: 0.0,
            y: 0.0,
            rotation: 0.0,
            flip_h: false,
            flip_v: false,
            props: props
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            legs: Default::default(),
        }
    }

    fn wire(a: (&str, &str), b: (&str, &str)) -> Wire {
        Wire {
            id: format!("{}{}{}{}", a.0, a.1, b.0, b.1),
            from: Endpoint::Pin {
                part: a.0.into(),
                pin: a.1.into(),
            },
            to: Endpoint::Pin {
                part: b.0.into(),
                pin: b.1.into(),
            },
            color: "#000".into(),
            points: Vec::new(),
            curved: false,
        }
    }

    /// Parts far from the breadboard, joined only by wires.
    fn project(parts: Vec<PlacedPart>, wires: Vec<Wire>) -> Project {
        let mut parts = parts;
        for (i, p) in parts.iter_mut().enumerate() {
            p.x = 2000.0 + i as f32 * 400.0;
            p.y = 2000.0;
        }
        Project {
            format: project::FILE_FORMAT_VERSION,
            breadboard: BreadboardKind::Half,
            breadboards: Vec::new(),
            parts,
            wires,
        }
    }

    #[test]
    fn led_with_resistor_on_battery_lights() {
        let p = project(
            vec![
                part("bat1", "battery-9v", &[]),
                part("r1", "resistor", &[("ohms", "470")]),
                part("led1", "led", &[("color", "red")]),
            ],
            vec![
                wire(("bat1", "+"), ("r1", "1")),
                wire(("r1", "2"), ("led1", "A")),
                wire(("led1", "K"), ("bat1", "-")),
            ],
        );
        let r = simulate(&p, &SimInput::default());
        assert!(r.converged);
        let led = &r.parts["led1"];
        // (9 - 1.85) / 471.5 = about 15 mA
        assert!(
            led.current > 0.012 && led.current < 0.017,
            "{}",
            led.current
        );
        assert!(led.on && !led.burnt);
        assert!(led.voltage > 1.7 && led.voltage < 2.0, "{}", led.voltage);
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    }

    #[test]
    fn led_without_resistor_burns() {
        let p = project(
            vec![part("bat1", "battery-9v", &[]), part("led1", "led", &[])],
            vec![
                wire(("bat1", "+"), ("led1", "A")),
                wire(("led1", "K"), ("bat1", "-")),
            ],
        );
        let r = simulate(&p, &SimInput::default());
        assert!(r.parts["led1"].burnt);
        assert!(r.warnings.iter().any(|w| w.contains("burnt")));
    }

    #[test]
    fn reversed_led_stays_dark() {
        let p = project(
            vec![
                part("bat1", "battery-9v", &[]),
                part("r1", "resistor", &[]),
                part("led1", "led", &[]),
            ],
            vec![
                wire(("bat1", "+"), ("r1", "1")),
                wire(("r1", "2"), ("led1", "K")),
                wire(("led1", "A"), ("bat1", "-")),
            ],
        );
        let r = simulate(&p, &SimInput::default());
        assert!(!r.parts["led1"].on);
        assert!(r.parts["led1"].current.abs() < 1e-6);
    }

    #[test]
    fn button_controls_led() {
        let parts = vec![
            part("bat1", "battery-9v", &[]),
            part("r1", "resistor", &[("ohms", "1000")]),
            part("sw1", "push-button-2pin", &[]),
            part("led1", "led", &[]),
        ];
        let wires = vec![
            wire(("bat1", "+"), ("sw1", "1")),
            wire(("sw1", "2"), ("r1", "1")),
            wire(("r1", "2"), ("led1", "A")),
            wire(("led1", "K"), ("bat1", "-")),
        ];
        let p = project(parts, wires);
        let off = simulate(&p, &SimInput::default());
        assert!(!off.parts["led1"].on);
        let on = simulate(
            &p,
            &SimInput {
                pressed: vec!["sw1".into()],
                ..Default::default()
            },
        );
        assert!(on.parts["led1"].on);
    }

    #[test]
    fn short_circuit_is_reported() {
        let p = project(
            vec![part("bat1", "battery-9v", &[])],
            vec![wire(("bat1", "+"), ("bat1", "-"))],
        );
        let r = simulate(&p, &SimInput::default());
        assert!(r.parts["bat1"].hot);
        assert!(r.warnings.iter().any(|w| w.starts_with("Short circuit")));
    }

    #[test]
    fn motor_speed_follows_the_voltage() {
        let speed = |volts: &str| {
            let p = project(
                vec![
                    part("9v1", "battery-9v", &[("volts", volts)]),
                    part("m1", "dc-motor", &[]),
                ],
                vec![
                    wire(("9v1", "+"), ("m1", "1")),
                    wire(("m1", "2"), ("9v1", "-")),
                ],
            );
            simulate(&p, &SimInput::default())
        };
        let (low, mid, high) = (speed("3"), speed("6"), speed("9"));
        let l = |r: &SimResult| r.parts["m1"].level;
        assert!(
            l(&low) > 0.0 && l(&low) < l(&mid) && l(&mid) < l(&high),
            "{} {} {}",
            l(&low),
            l(&mid),
            l(&high)
        );
    }

    fn supply_into(ohms: &str, props: &[(&str, &str)]) -> SimResult {
        let p = project(
            vec![
                part("ps1", "dc-supply", props),
                part("r1", "resistor", &[("ohms", ohms)]),
            ],
            vec![
                wire(("ps1", "+"), ("r1", "1")),
                wire(("r1", "2"), ("ps1", "-")),
            ],
        );
        simulate(&p, &SimInput::default())
    }

    #[test]
    fn common_anode_display_lights_when_its_segment_is_pulled_low() {
        for (kind, plus, minus) in [
            ("seven-segment", "A", "COM.1"),
            ("seven-segment-ca", "COM.1", "A"),
        ] {
            let p = project(
                vec![
                    part("bat1", "battery-9v", &[("volts", "3")]),
                    part("r1", "resistor", &[("ohms", "220")]),
                    part("d1", kind, &[]),
                ],
                vec![
                    wire(("bat1", "+"), ("r1", "1")),
                    wire(("r1", "2"), ("d1", plus)),
                    wire(("d1", minus), ("bat1", "-")),
                ],
            );
            let r = simulate(&p, &SimInput::default());
            let ch = &r.parts["d1"].channels;
            assert!(ch[0] > 0.0 && ch[1] == 0.0, "{kind}: {ch:?}");
        }
    }

    #[test]
    fn bench_supply_holds_its_voltage_below_the_limit() {
        // Default 5 V, 1 A limit; 100 ohms takes 50 mA.
        let r = supply_into("100", &[]);
        let s = &r.parts["ps1"];
        assert!((s.voltage - 5.0).abs() < 0.01, "{}", s.voltage);
        assert!((s.current - 0.05).abs() < 0.001, "{}", s.current);
        assert_eq!(s.level, 0.0);
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    }

    #[test]
    fn bench_supply_limits_the_current() {
        // 12 V into 2 ohms wants 6 A; a 0.5 A limit gives 1 V across it.
        let r = supply_into("2", &[("volts", "12"), ("current", "0.5")]);
        let s = &r.parts["ps1"];
        assert!((s.current - 0.5).abs() < 0.001, "{}", s.current);
        assert!((s.voltage - 1.0).abs() < 0.01, "{}", s.voltage);
        assert_eq!(s.level, 1.0);
        // A short on a bench supply is safe: it only holds the limit.
        let short = supply_into("0.01", &[]);
        assert!((short.parts["ps1"].current - 1.0).abs() < 0.01);
        assert!(!short.warnings.iter().any(|w| w.contains("Short")));
    }

    #[test]
    fn cells_in_series_add_up() {
        let p = project(
            vec![
                part("aa1", "cell-aa", &[]),
                part("aa2", "cell-aa", &[]),
                part("li1", "cell-18650", &[]),
                part("r1", "resistor", &[("ohms", "1000")]),
            ],
            vec![
                wire(("aa1", "-"), ("aa2", "+")),
                wire(("aa2", "-"), ("li1", "+")),
                wire(("aa1", "+"), ("r1", "1")),
                wire(("r1", "2"), ("li1", "-")),
            ],
        );
        let r = simulate(&p, &SimInput::default());
        let v = r.parts["r1"].voltage;
        assert!((v - 6.7).abs() < 0.01, "{v}");
        // A shorted 18650 is a real short circuit.
        let p = project(
            vec![part("li1", "cell-18650", &[])],
            vec![wire(("li1", "+"), ("li1", "-"))],
        );
        let r = simulate(&p, &SimInput::default());
        assert!(
            r.warnings
                .iter()
                .any(|w| w.starts_with("Short circuit! Cell 3.7 V (18650) 1")),
            "{:?}",
            r.warnings
        );
    }

    #[test]
    fn two_batteries_in_series_overload_but_do_not_short() {
        let p = project(
            vec![
                part("9v1", "battery-9v", &[]),
                part("9v2", "battery-9v", &[]),
                part("m1", "dc-motor", &[]),
            ],
            vec![
                wire(("9v1", "-"), ("9v2", "+")),
                wire(("9v1", "+"), ("m1", "1")),
                wire(("m1", "2"), ("9v2", "-")),
            ],
        );
        let r = simulate(&p, &SimInput::default());
        assert!(
            r.warnings.iter().all(|w| !w.starts_with("Short circuit")),
            "{:?}",
            r.warnings
        );
        assert!(
            r.warnings
                .iter()
                .any(|w| w.starts_with("Battery 9 V 1 is overloaded")),
            "{:?}",
            r.warnings
        );
        assert!(
            r.parts["m1"].hot && r.parts["m1"].level > 2.0,
            "{:?}",
            r.parts["m1"]
        );
    }

    #[test]
    fn arduino_5v_powers_led() {
        let p = project(
            vec![
                part("uno1", "arduino-uno", &[]),
                part("r1", "resistor", &[("ohms", "220")]),
                part("led1", "led", &[("color", "green")]),
            ],
            vec![
                wire(("uno1", "5V"), ("r1", "1")),
                wire(("r1", "2"), ("led1", "A")),
                wire(("led1", "K"), ("uno1", "GND.2")),
            ],
        );
        let r = simulate(&p, &SimInput::default());
        let i = r.parts["led1"].current;
        // (5 - 2.05) / 220 = about 13 mA
        assert!(i > 0.011 && i < 0.015, "{i}");
        assert!((r.pins["uno1:5V"] - 5.0).abs() < 0.05);
    }

    #[test]
    fn transistor_switches_led() {
        let base_r = |ohms: &str| {
            project(
                vec![
                    part("bat1", "battery-9v", &[]),
                    part("rb", "resistor", &[("ohms", ohms)]),
                    part("rc", "resistor", &[("ohms", "470")]),
                    part("led1", "led", &[]),
                    part("q1", "npn", &[]),
                ],
                vec![
                    wire(("bat1", "+"), ("rc", "1")),
                    wire(("rc", "2"), ("led1", "A")),
                    wire(("led1", "K"), ("q1", "C")),
                    wire(("q1", "E"), ("bat1", "-")),
                    wire(("bat1", "+"), ("rb", "1")),
                    wire(("rb", "2"), ("q1", "B")),
                ],
            )
        };
        let on = simulate(&base_r("10000"), &SimInput::default());
        assert!(on.converged);
        assert!(
            on.parts["led1"].current > 0.01,
            "{}",
            on.parts["led1"].current
        );
        // Base not driven: transistor off, LED dark.
        let mut p = base_r("10000");
        p.wires.pop();
        let off = simulate(&p, &SimInput::default());
        assert!(!off.parts["led1"].on);
    }

    #[test]
    fn pnp_switches_led_on_the_high_side() {
        // Emitter to +, LED from collector to -, base pulled low turns it on.
        let circuit = |base_low: bool| {
            let mut wires = vec![
                wire(("bat1", "+"), ("q1", "E")),
                wire(("q1", "C"), ("rc", "1")),
                wire(("rc", "2"), ("led1", "A")),
                wire(("led1", "K"), ("bat1", "-")),
                wire(("q1", "B"), ("rb", "1")),
            ];
            wires.push(if base_low {
                wire(("rb", "2"), ("bat1", "-"))
            } else {
                wire(("rb", "2"), ("bat1", "+"))
            });
            project(
                vec![
                    part("bat1", "battery-9v", &[]),
                    part("rb", "resistor", &[("ohms", "10000")]),
                    part("rc", "resistor", &[("ohms", "470")]),
                    part("led1", "led", &[]),
                    part("q1", "pnp", &[]),
                ],
                wires,
            )
        };
        let on = simulate(&circuit(true), &SimInput::default());
        assert!(on.converged);
        assert!(
            on.parts["led1"].current > 0.01,
            "{}",
            on.parts["led1"].current
        );
        let off = simulate(&circuit(false), &SimInput::default());
        assert!(off.converged);
        assert!(!off.parts["led1"].on);
    }

    #[test]
    fn toggle_switches_route_current() {
        // Battery + to the switch, each switch output lights its own LED.
        let lit = |kind: &str, on: &str| {
            let (common, outs): (&str, Vec<&str>) = match kind {
                "switch-spst" => ("1", vec!["2"]),
                "switch-spdt" => ("common", vec!["1", "2"]),
                _ => ("ca", vec!["1a", "2a"]),
            };
            let mut parts = vec![
                part("bat1", "battery-9v", &[]),
                part("sw1", kind, &[("on", on)]),
            ];
            let mut wires = vec![wire(("bat1", "+"), ("sw1", common))];
            for (i, o) in outs.iter().enumerate() {
                let (r, l) = (format!("r{i}"), format!("led{i}"));
                parts.push(part(&r, "resistor", &[("ohms", "1000")]));
                parts.push(part(&l, "led", &[]));
                wires.push(wire(("sw1", o), (&r, "1")));
                wires.push(wire((&r, "2"), (&l, "A")));
                wires.push(wire((&l, "K"), ("bat1", "-")));
            }
            let res = simulate(&project(parts, wires), &SimInput::default());
            (0..outs.len())
                .map(|i| res.parts[&format!("led{i}")].on)
                .collect::<Vec<_>>()
        };
        assert_eq!(lit("switch-spst", "0"), vec![false]);
        assert_eq!(lit("switch-spst", "1"), vec![true]);
        assert_eq!(lit("switch-spdt", "0"), vec![true, false]);
        assert_eq!(lit("switch-spdt", "1"), vec![false, true]);
        assert_eq!(lit("switch-dpdt", "0"), vec![true, false]);
        assert_eq!(lit("switch-dpdt", "1"), vec![false, true]);
    }

    #[test]
    fn thermistor_falls_with_heat() {
        let r = |t: &str| {
            let p = project(
                vec![
                    part("bat1", "battery-9v", &[]),
                    part("th", "thermistor", &[("temp", t)]),
                ],
                vec![
                    wire(("bat1", "+"), ("th", "1")),
                    wire(("th", "2"), ("bat1", "-")),
                ],
            );
            simulate(&p, &SimInput::default()).parts["th"].current
        };
        assert!(r("80") > r("25") * 5.0);
    }

    #[test]
    fn potentiometer_divides_voltage() {
        let p = project(
            vec![
                part("bat1", "battery-9v", &[]),
                part("pot1", "potentiometer", &[("position", "25")]),
            ],
            vec![
                wire(("bat1", "+"), ("pot1", "2")),
                wire(("pot1", "1"), ("bat1", "-")),
            ],
        );
        let r = simulate(&p, &SimInput::default());
        let w = r.pins["pot1:wiper"] - r.pins["pot1:1"];
        assert!((w - 9.0 * 0.25).abs() < 0.05, "{w}");
    }

    #[test]
    fn empty_project_is_fine() {
        let r = simulate(&project(vec![], vec![]), &SimInput::default());
        assert!(r.converged && r.parts.is_empty());
    }

    #[test]
    fn ir_sensor_output_goes_low_when_an_object_is_near() {
        let out = |d: &str| {
            let p = project(
                vec![
                    part("uno1", "arduino-uno", &[]),
                    part("ir1", "ir-sensor", &[("distance", d)]),
                ],
                vec![
                    wire(("uno1", "5V"), ("ir1", "VCC")),
                    wire(("ir1", "GND"), ("uno1", "GND.1")),
                ],
            );
            let r = simulate(&p, &SimInput::default());
            (r.pins["ir1:OUT"] - r.pins["ir1:GND"], r.parts["ir1"].on)
        };
        let (far, far_on) = out("25");
        let (near, near_on) = out("5");
        assert!(far > 4.5 && !far_on, "{far}");
        assert!(near < 0.1 && near_on, "{near}");
    }
}
