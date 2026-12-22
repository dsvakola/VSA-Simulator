//! Breadboard geometry and built-in connections.
//!
//! Positions are in drawing units where one hole pitch (0.1 inch) is 10 units.
//! Every hole belongs to a strip: holes in the same strip are joined inside the
//! breadboard, exactly as the metal clips join them on a real one.

use serde::Serialize;

/// Distance between two neighbouring holes, in drawing units.
pub const PITCH: f32 = 10.0;

const MARGIN_X: f32 = 24.0;
const TERMINAL_LETTERS: [char; 20] = [
    'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'p', 'q', 'r', 's',
    't',
];
/// Distance from row j of the upper board to row k of the lower one on a
/// double breadboard. With it, a board whose header rows are 0.9 inch apart
/// sits in rows h and l, leaving rows f-g and m-o free on each side.
const JOINT: f32 = 6.0 * PITCH;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BreadboardKind {
    Full,
    Half,
    Mini,
    /// Two half breadboards joined along their long side with the power
    /// rails between them removed: room for wide boards such as the ESP32.
    Double,
    /// No breadboard: parts are wired to each other directly.
    None,
}

impl BreadboardKind {
    fn columns(self) -> u32 {
        match self {
            BreadboardKind::Full => 63,
            BreadboardKind::Half | BreadboardKind::Double => 30,
            BreadboardKind::Mini => 17,
            BreadboardKind::None => 0,
        }
    }

    fn has_rails(self) -> bool {
        !matches!(self, BreadboardKind::Mini | BreadboardKind::None)
    }

    /// Number of boards stacked one above the other.
    fn sections(self) -> usize {
        if self == BreadboardKind::Double {
            2
        } else {
            1
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RailPolarity {
    Positive,
    Negative,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hole {
    /// Name printed on real boards, for example `a12`, or `tp3` for the third
    /// hole of the top positive rail.
    pub id: String,
    pub x: f32,
    pub y: f32,
    /// Index of the strip this hole belongs to.
    pub strip: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rail {
    pub polarity: RailPolarity,
    /// Y position of the coloured line drawn beside the rail.
    pub line_y: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Label {
    pub text: String,
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BreadboardLayout {
    pub kind: BreadboardKind,
    pub width: f32,
    pub height: f32,
    /// Y range of the centre channel that separates rows a-e from f-j.
    pub channel_y: f32,
    pub channel_height: f32,
    /// Further centre channels (double breadboard), by their top Y.
    pub more_channels: Vec<f32>,
    /// Where two boards are joined (double breadboard), as a Y position.
    pub seams: Vec<f32>,
    pub holes: Vec<Hole>,
    pub rails: Vec<Rail>,
    pub labels: Vec<Label>,
    pub strip_count: u32,
}

impl BreadboardLayout {
    pub fn new(kind: BreadboardKind) -> Self {
        if kind == BreadboardKind::None {
            return BreadboardLayout {
                kind,
                width: 0.0,
                height: 0.0,
                channel_y: 0.0,
                channel_height: 0.0,
                more_channels: Vec::new(),
                seams: Vec::new(),
                holes: Vec::new(),
                rails: Vec::new(),
                labels: Vec::new(),
                strip_count: 0,
            };
        }
        let columns = kind.columns();
        let rails = kind.has_rails();
        let mut holes = Vec::new();
        let mut rail_list = Vec::new();
        let mut labels = Vec::new();
        let mut strip: u32 = 0;

        let col_x = |c: u32| MARGIN_X + (c as f32 - 1.0) * PITCH;
        let rail_block = if rails { 3.0 * PITCH } else { 0.0 };
        let top = 14.0 + rail_block;
        let sections = kind.sections();
        let rows = 10 * sections;
        // Rows a-e, then the centre channel (3 pitches high), then f-j. A
        // double board repeats this as k-o and p-t after the joint.
        let row_y = |r: usize| {
            let board = r / 10;
            let gap = if r % 10 >= 5 { 2.0 * PITCH } else { 0.0 };
            let joint = board as f32 * (JOINT + 11.0 * PITCH);
            top + PITCH + (r % 10) as f32 * PITCH + gap + joint
        };
        let channel_y = row_y(4) + PITCH * 0.5;
        let channel_height = PITCH * 2.0;
        let more_channels = (1..sections)
            .map(|b| row_y(b * 10 + 4) + PITCH * 0.5)
            .collect();
        let seams = (1..sections)
            .map(|b| (row_y(b * 10 - 1) + row_y(b * 10)) / 2.0)
            .collect();
        let terminal_bottom = row_y(rows - 1);
        let height = terminal_bottom + PITCH * 2.0 + rail_block;
        let width = col_x(columns) + MARGIN_X;

        // Top rails: negative on the outside, positive inside (common layout).
        if rails {
            add_rail(
                &mut holes,
                &mut rail_list,
                &mut strip,
                columns,
                "tn",
                RailPolarity::Negative,
                12.0,
                4.0,
            );
            add_rail(
                &mut holes,
                &mut rail_list,
                &mut strip,
                columns,
                "tp",
                RailPolarity::Positive,
                22.0,
                30.0,
            );
        }

        // Terminal strips: each column has one strip for every five rows
        // (a-e, f-j, and k-o, p-t on a double board).
        for c in 1..=columns {
            let first = strip;
            strip += 2 * sections as u32;
            for (r, letter) in TERMINAL_LETTERS.iter().take(rows).enumerate() {
                holes.push(Hole {
                    id: format!("{letter}{c}"),
                    x: col_x(c),
                    y: row_y(r),
                    strip: first + (r / 5) as u32,
                });
            }
            if c == 1 || c % 5 == 0 {
                for b in 0..sections {
                    labels.push(Label {
                        text: c.to_string(),
                        x: col_x(c),
                        y: row_y(b * 10) - PITCH * 0.75,
                    });
                    labels.push(Label {
                        text: c.to_string(),
                        x: col_x(c),
                        y: row_y(b * 10 + 9) + PITCH * 1.15,
                    });
                }
            }
        }
        for (r, letter) in TERMINAL_LETTERS.iter().take(rows).enumerate() {
            let y = row_y(r) + 3.0;
            labels.push(Label {
                text: letter.to_string(),
                x: MARGIN_X - PITCH * 1.2,
                y,
            });
            labels.push(Label {
                text: letter.to_string(),
                x: col_x(columns) + PITCH * 1.2,
                y,
            });
        }

        if rails {
            let base = terminal_bottom + PITCH * 2.0;
            add_rail(
                &mut holes,
                &mut rail_list,
                &mut strip,
                columns,
                "bp",
                RailPolarity::Positive,
                base + 8.0,
                base,
            );
            add_rail(
                &mut holes,
                &mut rail_list,
                &mut strip,
                columns,
                "bn",
                RailPolarity::Negative,
                base + 18.0,
                base + 26.0,
            );
        }

        BreadboardLayout {
            kind,
            width,
            height,
            channel_y,
            channel_height,
            more_channels,
            seams,
            holes,
            rails: rail_list,
            labels,
            strip_count: strip,
        }
    }

    /// Finds a hole by its printed name.
    pub fn hole(&self, id: &str) -> Option<&Hole> {
        self.holes.iter().find(|h| h.id == id)
    }

    /// True when two holes are joined inside the breadboard.
    pub fn connected(&self, a: &str, b: &str) -> bool {
        match (self.hole(a), self.hole(b)) {
            (Some(x), Some(y)) => x.strip == y.strip,
            _ => false,
        }
    }
}

/// Adds one power rail. Rail holes come in groups of five with a one-pitch
/// gap between groups, as on real breadboards. The whole rail is one strip.
#[allow(clippy::too_many_arguments)]
fn add_rail(
    holes: &mut Vec<Hole>,
    rails: &mut Vec<Rail>,
    strip: &mut u32,
    columns: u32,
    prefix: &str,
    polarity: RailPolarity,
    y: f32,
    line_y: f32,
) {
    let mut n = 0;
    // Skip the first column, then 5 holes on, 1 off.
    for c in 2..columns {
        if (c - 2) % 6 == 5 {
            continue;
        }
        n += 1;
        holes.push(Hole {
            id: format!("{prefix}{n}"),
            x: MARGIN_X + (c as f32 - 1.0) * PITCH,
            y,
            strip: *strip,
        });
    }
    rails.push(Rail {
        polarity,
        line_y,
        y,
    });
    *strip += 1;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_board_has_expected_holes() {
        let b = BreadboardLayout::new(BreadboardKind::Half);
        let is_rail = |id: &str| ["tn", "tp", "bp", "bn"].iter().any(|p| id.starts_with(p));
        let terminal = b.holes.iter().filter(|h| !is_rail(&h.id)).count();
        assert_eq!(terminal, 300);
        assert!(b.hole("a1").is_some());
        assert!(b.hole("j30").is_some());
        assert!(b.hole("a31").is_none());
        assert_eq!(b.rails.len(), 4);
    }

    #[test]
    fn column_halves_are_joined_but_not_across_channel() {
        let b = BreadboardLayout::new(BreadboardKind::Half);
        assert!(b.connected("a5", "e5"));
        assert!(b.connected("f5", "j5"));
        assert!(!b.connected("e5", "f5"));
        assert!(!b.connected("a5", "a6"));
    }

    #[test]
    fn no_breadboard_has_no_holes() {
        let b = BreadboardLayout::new(BreadboardKind::None);
        assert!(b.holes.is_empty() && b.rails.is_empty() && b.labels.is_empty());
        assert_eq!(b.strip_count, 0);
    }

    #[test]
    fn rails_run_the_full_length() {
        let b = BreadboardLayout::new(BreadboardKind::Half);
        let first = b.hole("tp1").map(|h| h.strip);
        let last_n = b.holes.iter().filter(|h| h.id.starts_with("tp")).count();
        let last = b.hole(&format!("tp{last_n}")).map(|h| h.strip);
        assert_eq!(first, last);
        assert!(!b.connected("tp1", "tn1"));
        assert!(!b.connected("tp1", "bp1"));
        assert!(!b.connected("tp1", "a1"));
    }

    #[test]
    fn hole_ids_are_unique_and_strips_counted() {
        for kind in [
            BreadboardKind::Full,
            BreadboardKind::Half,
            BreadboardKind::Mini,
            BreadboardKind::Double,
        ] {
            let b = BreadboardLayout::new(kind);
            let mut ids: Vec<&str> = b.holes.iter().map(|h| h.id.as_str()).collect();
            ids.sort_unstable();
            let before = ids.len();
            ids.dedup();
            assert_eq!(before, ids.len(), "{kind:?} has duplicate hole ids");
            assert!(b.holes.iter().all(|h| h.strip < b.strip_count));
            assert!(b.holes.iter().all(|h| h.x > 0.0 && h.x < b.width));
            assert!(b.holes.iter().all(|h| h.y > 0.0 && h.y < b.height));
        }
    }

    #[test]
    fn mini_board_has_no_rails() {
        let b = BreadboardLayout::new(BreadboardKind::Mini);
        assert!(b.rails.is_empty());
        assert_eq!(b.holes.len(), 170);
    }

    #[test]
    fn double_board_has_two_halves_and_room_for_an_esp32() {
        let b = BreadboardLayout::new(BreadboardKind::Double);
        assert_eq!(b.rails.len(), 4);
        assert!(b.hole("t30").is_some());
        assert!(b.connected("k5", "o5"));
        assert!(b.connected("p5", "t5"));
        assert!(!b.connected("j5", "k5"));
        assert!(!b.connected("o5", "p5"));
        assert_eq!(b.more_channels.len(), 1);
        assert_eq!(b.seams.len(), 1);
        // Header rows 0.9 inch apart fit rows h and l.
        let (h, l) = (b.hole("h3").map(|x| x.y), b.hole("l3").map(|x| x.y));
        assert_eq!(l.zip(h).map(|(l, h)| l - h), Some(90.0));
    }
}
