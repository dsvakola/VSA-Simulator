//! The parts students can place. Each part lists its pins with positions in
//! drawing units (10 units = 0.1 inch = one breadboard hole), measured from the
//! part's origin. Pins that sit on the 10-unit grid drop straight into
//! breadboard holes.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    Boards,
    /// Bare microcontroller chips that sit on the breadboard.
    Chips,
    Passive,
    Inputs,
    Lights,
    Displays,
    Sensors,
    Motion,
    Logic,
    Power,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PinDef {
    pub name: String,
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartDef {
    /// Stable id saved in project files, for example `led`.
    pub kind: &'static str,
    pub name: &'static str,
    pub category: Category,
    /// Drawing box, from (0, 0) at the top-left corner of the box.
    pub width: f32,
    pub height: f32,
    pub pins: Vec<PinDef>,
    /// Groups of pins joined inside the part (for example the two legs on
    /// each side of a push button).
    pub joined: Vec<Vec<&'static str>>,
    /// True when the part normally sits on the breadboard.
    pub breadboard_friendly: bool,
}

const P: f32 = 10.0;

fn pin(name: &str, x: f32, y: f32) -> PinDef {
    PinDef {
        name: name.to_string(),
        x,
        y,
    }
}

/// A row of pins `names`, starting at (x, y) and stepping `step` along x.
fn row(names: &[&str], x: f32, y: f32, step: f32) -> Vec<PinDef> {
    names
        .iter()
        .enumerate()
        .map(|(i, n)| pin(n, x + i as f32 * step, y))
        .collect()
}

fn simple(
    kind: &'static str,
    name: &'static str,
    category: Category,
    width: f32,
    height: f32,
    pins: Vec<PinDef>,
) -> PartDef {
    PartDef {
        kind,
        name,
        category,
        width,
        height,
        pins,
        joined: Vec::new(),
        breadboard_friendly: true,
    }
}

/// Two rows of pins for a board or chip that straddles the breadboard
/// channel. `top` runs left to right along the top row; `bottom` likewise.
fn two_rows(top: &[&str], bottom: &[&str], x: f32, y_top: f32, y_bottom: f32) -> Vec<PinDef> {
    let mut v = row(top, x, y_top, P);
    v.extend(row(bottom, x, y_bottom, P));
    v
}

pub fn catalogue() -> Vec<PartDef> {
    let mut parts = Vec::new();

    // ---- Boards ----
    // Arduino Uno: 2.7 x 2.1 inch. Headers along the top and bottom edges.
    // Header positions follow the real board, including the 0.16 inch gap
    // between pins 8 and 7.
    let mut uno_pins = row(
        &[
            "SCL", "SDA", "AREF", "GND.1", "D13", "D12", "D11", "D10", "D9", "D8",
        ],
        76.0,
        10.0,
        P,
    );
    uno_pins.extend(row(
        &["D7", "D6", "D5", "D4", "D3", "D2", "D1", "D0"],
        182.0,
        10.0,
        P,
    ));
    uno_pins.extend(row(
        &["IOREF", "RESET", "3V3", "5V", "GND.2", "GND.3", "VIN"],
        124.0,
        200.0,
        P,
    ));
    uno_pins.extend(row(&["A0", "A1", "A2", "A3", "A4", "A5"], 202.0, 200.0, P));
    parts.push(PartDef {
        kind: "arduino-uno",
        name: "Arduino Uno",
        category: Category::Boards,
        width: 270.0,
        height: 210.0,
        pins: uno_pins,
        // SDA and SCL beside AREF are the same pins as A4 and A5.
        joined: vec![
            vec!["GND.1", "GND.2", "GND.3"],
            vec!["SDA", "A4"],
            vec!["SCL", "A5"],
        ],
        breadboard_friendly: false,
    });

    // Arduino Uno SMD: the same board and pins with a small surface-mount chip.
    if let Some(uno) = parts.last().cloned() {
        parts.push(PartDef {
            kind: "arduino-uno-smd",
            name: "Arduino Uno SMD",
            ..uno
        });
    }

    // Arduino Nano: 15 pins per side, rows 0.6 inch apart, so it straddles
    // the channel with pins in rows d and h.
    let nano_top = [
        "D12", "D11", "D10", "D9", "D8", "D7", "D6", "D5", "D4", "D3", "D2", "GND.1", "RESET.1",
        "D0", "D1",
    ];
    let nano_bottom = [
        "D13", "3V3", "AREF", "A0", "A1", "A2", "A3", "A4", "A5", "A6", "A7", "5V", "RESET.2",
        "GND.2", "VIN",
    ];
    parts.push(PartDef {
        kind: "arduino-nano",
        name: "Arduino Nano",
        category: Category::Boards,
        width: 180.0,
        height: 80.0,
        pins: two_rows(&nano_top, &nano_bottom, 20.0, 10.0, 70.0),
        joined: vec![vec!["GND.1", "GND.2"], vec!["RESET.1", "RESET.2"]],
        breadboard_friendly: true,
    });

    // Arduino Mega 2560: 4.0 x 2.1 inch. The first headers sit where the
    // Uno's do (shields fit); then the communication header (14 to 21), the
    // analog pins A8 to A15, and the double header 22 to 53 at the right end
    // (even pins on the inner row, 5 V at the top, GND at the bottom).
    let mut mega_pins = row(
        &[
            "SCL", "SDA", "AREF", "GND.1", "D13", "D12", "D11", "D10", "D9", "D8",
        ],
        76.0,
        10.0,
        P,
    );
    mega_pins.extend(row(
        &["D7", "D6", "D5", "D4", "D3", "D2", "D1", "D0"],
        182.0,
        10.0,
        P,
    ));
    mega_pins.extend(row(
        &["D14", "D15", "D16", "D17", "D18", "D19", "D20", "D21"],
        272.0,
        10.0,
        P,
    ));
    mega_pins.extend(row(
        &["IOREF", "RESET", "3V3", "5V", "GND.2", "GND.3", "VIN"],
        124.0,
        200.0,
        P,
    ));
    mega_pins.extend(row(
        &["A0", "A1", "A2", "A3", "A4", "A5", "A6", "A7"],
        202.0,
        200.0,
        P,
    ));
    mega_pins.extend(row(
        &["A8", "A9", "A10", "A11", "A12", "A13", "A14", "A15"],
        292.0,
        200.0,
        P,
    ));
    mega_pins.push(pin("5V.2", 380.0, 25.0));
    mega_pins.push(pin("5V.3", 390.0, 25.0));
    for k in 0..16 {
        let y = 35.0 + k as f32 * P;
        mega_pins.push(PinDef {
            name: format!("D{}", 22 + 2 * k),
            x: 380.0,
            y,
        });
        mega_pins.push(PinDef {
            name: format!("D{}", 23 + 2 * k),
            x: 390.0,
            y,
        });
    }
    mega_pins.push(pin("GND.4", 380.0, 195.0));
    mega_pins.push(pin("GND.5", 390.0, 195.0));
    parts.push(PartDef {
        kind: "arduino-mega",
        name: "Arduino Mega 2560",
        category: Category::Boards,
        width: 400.0,
        height: 210.0,
        pins: mega_pins,
        // SDA and SCL beside AREF are the same pins as 20 and 21.
        joined: vec![
            vec!["GND.1", "GND.2", "GND.3", "GND.4", "GND.5"],
            vec!["5V", "5V.2", "5V.3"],
            vec!["SDA", "D20"],
            vec!["SCL", "D21"],
        ],
        breadboard_friendly: false,
    });

    // ESP32 DevKit (30 pins): rows 0.9 inch apart. Seen from the component
    // side with the USB socket on the left and the antenna on the right.
    let esp32_top = [
        "VIN", "GND.2", "D13", "D12", "D14", "D27", "D26", "D25", "D33", "D32", "D35", "D34", "VN",
        "VP", "EN",
    ];
    let esp32_bottom = [
        "3V3", "GND.1", "D15", "D2", "D4", "RX2", "TX2", "D5", "D18", "D19", "D21", "RX0", "TX0",
        "D22", "D23",
    ];
    parts.push(PartDef {
        kind: "esp32-devkit",
        name: "ESP32 DevKit",
        category: Category::Boards,
        width: 200.0,
        height: 110.0,
        pins: two_rows(&esp32_top, &esp32_bottom, 30.0, 10.0, 100.0),
        joined: vec![vec!["GND.1", "GND.2"]],
        breadboard_friendly: true,
    });

    // ESP8266 NodeMCU: 15 pins per side, rows 0.9 inch apart. Seen from the
    // component side with the USB socket on the left and the antenna on the
    // right, so D0 and A0 are at the right end.
    let node_top = [
        "VIN", "GND.4", "RST", "EN", "3V3.3", "GND.3", "CLK", "SD0", "CMD", "SD1", "SD2", "SD3",
        "RSV.2", "RSV.1", "A0",
    ];
    let node_bottom = [
        "3V3.2", "GND.2", "TX", "RX", "D8", "D7", "D6", "D5", "GND.1", "3V3.1", "D4", "D3", "D2",
        "D1", "D0",
    ];
    parts.push(PartDef {
        kind: "esp8266-nodemcu",
        name: "ESP8266 NodeMCU",
        category: Category::Boards,
        width: 200.0,
        height: 110.0,
        pins: two_rows(&node_top, &node_bottom, 30.0, 10.0, 100.0),
        joined: vec![
            vec!["GND.1", "GND.2", "GND.3", "GND.4"],
            vec!["3V3.1", "3V3.2", "3V3.3"],
        ],
        breadboard_friendly: true,
    });

    // Raspberry Pi Pico W: 20 pins per side, rows 0.7 inch apart.
    // Seen from the component side with the USB socket on the left: pins 40
    // to 21 run along the top edge and pins 1 to 20 along the bottom.
    let pico_top = [
        "VBUS", "VSYS", "GND.5", "3V3_EN", "3V3", "ADC_VREF", "GP28", "GND.6", "GP27", "GP26",
        "RUN", "GP22", "GND.7", "GP21", "GP20", "GP19", "GP18", "GND.8", "GP17", "GP16",
    ];
    let pico_bottom = [
        "GP0", "GP1", "GND.1", "GP2", "GP3", "GP4", "GP5", "GND.2", "GP6", "GP7", "GP8", "GP9",
        "GND.3", "GP10", "GP11", "GP12", "GP13", "GND.4", "GP14", "GP15",
    ];
    parts.push(PartDef {
        kind: "pico-w",
        name: "Raspberry Pi Pico W",
        category: Category::Boards,
        width: 220.0,
        height: 90.0,
        pins: two_rows(&pico_top, &pico_bottom, 15.0, 10.0, 80.0),
        joined: vec![vec![
            "GND.1", "GND.2", "GND.3", "GND.4", "GND.5", "GND.6", "GND.7", "GND.8",
        ]],
        breadboard_friendly: true,
    });

    // ---- Power ----
    let mut battery = simple(
        "battery-9v",
        "Battery 9 V",
        Category::Power,
        60.0,
        90.0,
        vec![pin("+", 20.0, 0.0), pin("-", 40.0, 0.0)],
    );
    battery.breadboard_friendly = false;
    parts.push(battery);
    // Single cells lying in a holder, a USB power bank and a bench supply.
    // Each has its + and - terminals along the top edge.
    for (kind, name, width, height, plus, minus) in [
        ("cell-aa", "Cell 1.5 V (AA)", 90.0, 30.0, 10.0, 80.0),
        ("cell-18650", "Cell 3.7 V (18650)", 90.0, 30.0, 10.0, 80.0),
        (
            "power-bank-5v",
            "Power bank 5 V (USB)",
            80.0,
            50.0,
            30.0,
            50.0,
        ),
        ("dc-supply", "Variable DC supply", 110.0, 80.0, 40.0, 70.0),
    ] {
        let mut part = simple(
            kind,
            name,
            Category::Power,
            width,
            height,
            vec![pin("+", plus, 0.0), pin("-", minus, 0.0)],
        );
        part.breadboard_friendly = false;
        parts.push(part);
    }

    // ---- Passive ----
    parts.push(simple(
        "resistor",
        "Resistor",
        Category::Passive,
        40.0,
        10.0,
        vec![pin("1", 0.0, 5.0), pin("2", 40.0, 5.0)],
    ));
    // Ceramic capacitor (no polarity), for crystals and decoupling.
    parts.push(simple(
        "capacitor-ceramic",
        "Ceramic capacitor",
        Category::Passive,
        20.0,
        30.0,
        vec![pin("1", 5.0, 0.0), pin("2", 15.0, 0.0)],
    ));
    // Quartz crystal in an HC-49 can, legs 0.2 inch apart.
    parts.push(simple(
        "crystal",
        "Crystal",
        Category::Passive,
        30.0,
        30.0,
        // Legs one breadboard hole apart, to plug straight into XTAL1 and XTAL2.
        vec![pin("1", 10.0, 0.0), pin("2", 20.0, 0.0)],
    ));
    parts.push(simple(
        "crystal-caps",
        "Crystal with 22 pF capacitors",
        Category::Passive,
        30.0,
        30.0,
        // Legs on top, body hanging below, so it drops straight under a chip's
        // pin row: X, X, GND from left to right (flip it when GND comes first).
        row(&["X1", "X2", "GND"], 5.0, 0.0, P),
    ));
    parts.push(simple(
        "potentiometer",
        "Potentiometer",
        Category::Passive,
        40.0,
        40.0,
        row(&["1", "wiper", "2"], 10.0, 40.0, P),
    ));
    parts.push(simple(
        "capacitor",
        "Capacitor",
        Category::Passive,
        20.0,
        30.0,
        vec![pin("+", 5.0, 30.0), pin("-", 15.0, 30.0)],
    ));
    parts.push(simple(
        "diode",
        "Diode",
        Category::Passive,
        40.0,
        10.0,
        vec![pin("A", 0.0, 5.0), pin("K", 40.0, 5.0)],
    ));

    // ---- Inputs ----
    // 6 mm push button straddling the channel: pins 0.2 inch across and
    // 0.3 inch down. The two pins on each side are joined.
    let mut button = simple(
        "push-button",
        "Push button",
        Category::Inputs,
        40.0,
        50.0,
        vec![
            pin("1a", 10.0, 10.0),
            pin("2a", 30.0, 10.0),
            pin("1b", 10.0, 40.0),
            pin("2b", 30.0, 40.0),
        ],
    );
    button.joined = vec![vec!["1a", "1b"], vec!["2a", "2b"]];
    parts.push(button);
    // 2-pin push button: one leg above and one below, 0.3 inch apart, so it
    // sits across the centre channel like the 4-pin one.
    parts.push(simple(
        "push-button-2pin",
        "Push button (2-pin)",
        Category::Inputs,
        30.0,
        50.0,
        vec![pin("1", 15.0, 10.0), pin("2", 15.0, 40.0)],
    ));
    parts.push(simple(
        "slide-switch",
        "Slide switch",
        Category::Inputs,
        40.0,
        30.0,
        row(&["1", "common", "2"], 10.0, 30.0, P),
    ));
    // Toggle switches. Click them while simulating to flip the lever.
    parts.push(simple(
        "switch-spst",
        "Toggle switch SPST",
        Category::Inputs,
        30.0,
        30.0,
        row(&["1", "2"], 10.0, 30.0, P),
    ));
    parts.push(simple(
        "switch-spdt",
        "Toggle switch SPDT",
        Category::Inputs,
        40.0,
        30.0,
        row(&["1", "common", "2"], 10.0, 30.0, P),
    ));
    // DPDT: one pole above and one below the centre channel, so the two
    // poles never share a breadboard strip.
    parts.push(simple(
        "switch-dpdt",
        "Toggle switch DPDT",
        Category::Inputs,
        40.0,
        50.0,
        two_rows(&["1a", "ca", "2a"], &["1b", "cb", "2b"], 10.0, 10.0, 40.0),
    ));
    parts.push(simple(
        "thermistor",
        "Thermistor NTC",
        Category::Sensors,
        20.0,
        30.0,
        vec![pin("1", 5.0, 30.0), pin("2", 15.0, 30.0)],
    ));
    parts.push(simple(
        "ldr",
        "LDR",
        Category::Sensors,
        20.0,
        30.0,
        vec![pin("1", 5.0, 30.0), pin("2", 15.0, 30.0)],
    ));

    // ---- Lights ----
    parts.push(simple(
        "led",
        "LED",
        Category::Lights,
        20.0,
        40.0,
        vec![pin("A", 5.0, 40.0), pin("K", 15.0, 40.0)],
    ));
    parts.push(simple(
        "rgb-led",
        "RGB LED",
        Category::Lights,
        40.0,
        40.0,
        row(&["R", "K", "G", "B"], 5.0, 40.0, P),
    ));
    // RGB LED with only two legs: a chip inside cycles through the colours.
    parts.push(simple(
        "rgb-led-2pin",
        "RGB LED, 2 legs",
        Category::Lights,
        20.0,
        40.0,
        vec![pin("A", 5.0, 40.0), pin("K", 15.0, 40.0)],
    ));
    // 0.5 inch 7-segment displays, 10 pins in two rows 0.6 inch apart (same
    // pinout for both): FND500 is common cathode, FND507 common anode.
    for (kind, name) in [
        ("seven-segment", "7-segment FND500"),
        ("seven-segment-ca", "7-segment FND507"),
    ] {
        let mut d = simple(
            kind,
            name,
            Category::Displays,
            60.0,
            80.0,
            two_rows(
                &["G", "F", "COM.1", "A", "B"],
                &["E", "D", "COM.2", "C", "DP"],
                10.0,
                10.0,
                70.0,
            ),
        );
        d.joined = vec![vec!["COM.1", "COM.2"]];
        parts.push(d);
    }

    // ---- Displays (modules wired with jumper wires) ----
    // LCD 16x2 with an I2C backpack: 80 x 36 mm, four header pins on the left.
    let mut lcd = simple(
        "lcd-i2c",
        "LCD 16x2 (I2C)",
        Category::Displays,
        320.0,
        140.0,
        vec![
            pin("GND", 10.0, 55.0),
            pin("VCC", 10.0, 65.0),
            pin("SDA", 10.0, 75.0),
            pin("SCL", 10.0, 85.0),
        ],
    );
    lcd.breadboard_friendly = false;
    parts.push(lcd);
    parts.push(simple(
        "oled-ssd1306",
        "OLED 0.96 in",
        Category::Displays,
        60.0,
        60.0,
        row(&["GND", "VCC", "SCL", "SDA"], 15.0, 10.0, P),
    ));

    // ---- Sensors ----
    parts.push(simple(
        "hc-sr04",
        "Ultrasonic HC-SR04",
        Category::Sensors,
        90.0,
        50.0,
        row(&["VCC", "TRIG", "ECHO", "GND"], 30.0, 50.0, P),
    ));
    parts.push(simple(
        "dht11",
        "DHT11",
        Category::Sensors,
        40.0,
        60.0,
        row(&["VCC", "DATA", "NC", "GND"], 5.0, 60.0, P),
    ));
    parts.push(simple(
        "ir-obstacle",
        "IR obstacle sensor",
        Category::Sensors,
        60.0,
        140.0,
        row(&["OUT", "GND", "VCC"], 20.0, 140.0, P),
    ));
    parts.push(simple(
        "pir",
        "PIR motion",
        Category::Sensors,
        60.0,
        60.0,
        row(&["VCC", "OUT", "GND"], 20.0, 60.0, P),
    ));

    // ---- Sound and motion ----
    parts.push(simple(
        "buzzer",
        "Buzzer",
        Category::Motion,
        30.0,
        50.0,
        // One leg above and one below, 0.3 inch apart, like the 2-pin button.
        vec![pin("+", 15.0, 10.0), pin("-", 15.0, 40.0)],
    ));
    let mut servo = simple(
        "servo",
        "Servo SG90",
        Category::Motion,
        120.0,
        60.0,
        row(&["GND", "V+", "SIG"], 100.0, 20.0, P),
    );
    servo.breadboard_friendly = false;
    parts.push(servo);
    let mut motor = simple(
        "dc-motor",
        "DC motor",
        Category::Motion,
        80.0,
        50.0,
        vec![pin("1", 10.0, 50.0), pin("2", 30.0, 50.0)],
    );
    motor.breadboard_friendly = false;
    parts.push(motor);
    let mut relay = simple(
        "relay",
        "Relay module",
        Category::Motion,
        60.0,
        80.0,
        row(&["VCC", "GND", "IN"], 20.0, 80.0, P),
    );
    relay.breadboard_friendly = false;
    parts.push(relay);

    // 16x2 character LCD without the I2C backpack: its 16 pins plug into
    // the breadboard along the bottom edge.
    parts.push(simple(
        "lcd-16x2",
        "LCD 16x2 (parallel)",
        Category::Displays,
        320.0,
        140.0,
        row(
            &[
                "VSS", "VDD", "V0", "RS", "RW", "E", "D0", "D1", "D2", "D3", "D4", "D5", "D6",
                "D7", "A", "K",
            ],
            30.0,
            140.0,
            P,
        ),
    ));

    // ---- Development boards: chip, crystal and its capacitors, reset button and
    // power LED on one board, powered from USB (5 V) while simulating. Male
    // header pins along both long edges, 0.9 inch apart: the board plugs into
    // rows h and l of a double breadboard, leaving rows f-g and m-o free. ----
    parts.push(PartDef {
        kind: "dev-8051",
        name: "8051 development board",
        category: Category::Boards,
        width: 220.0,
        height: 100.0,
        pins: two_rows(
            &[
                "P0.0", "P0.1", "P0.2", "P0.3", "P0.4", "P0.5", "P0.6", "P0.7", "P2.0", "P2.1",
                "P2.2", "P2.3", "P2.4", "P2.5", "P2.6", "P2.7", "5V", "GND.1",
            ],
            &[
                "P1.0", "P1.1", "P1.2", "P1.3", "P1.4", "P1.5", "P1.6", "P1.7", "P3.0", "P3.1",
                "P3.2", "P3.3", "P3.4", "P3.5", "P3.6", "P3.7", "RST", "GND.2",
            ],
            20.0,
            5.0,
            95.0,
        ),
        joined: vec![vec!["GND.1", "GND.2"]],
        breadboard_friendly: true,
    });
    parts.push(PartDef {
        kind: "dev-atmega8",
        name: "ATmega8 development board",
        category: Category::Boards,
        width: 200.0,
        height: 100.0,
        pins: two_rows(
            &[
                "PD0", "PD1", "PD2", "PD3", "PD4", "PD5", "PD6", "PD7", "PB0", "PB1", "PB2", "PB3",
                "PB4", "PB5", "5V", "GND.1",
            ],
            &["PC0", "PC1", "PC2", "PC3", "PC4", "PC5", "RESET", "GND.2"],
            20.0,
            5.0,
            95.0,
        ),
        joined: vec![vec!["GND.1", "GND.2"]],
        breadboard_friendly: true,
    });
    parts.push(PartDef {
        kind: "dev-atmega16",
        name: "ATmega16/32 development board",
        category: Category::Boards,
        width: 220.0,
        height: 100.0,
        pins: two_rows(
            &[
                "PA0", "PA1", "PA2", "PA3", "PA4", "PA5", "PA6", "PA7", "PB0", "PB1", "PB2", "PB3",
                "PB4", "PB5", "PB6", "PB7", "5V", "GND.1",
            ],
            &[
                "PC0", "PC1", "PC2", "PC3", "PC4", "PC5", "PC6", "PC7", "PD0", "PD1", "PD2", "PD3",
                "PD4", "PD5", "PD6", "PD7", "RESET", "GND.2",
            ],
            20.0,
            5.0,
            95.0,
        ),
        joined: vec![vec!["GND.1", "GND.2"]],
        breadboard_friendly: true,
    });
    parts.push(PartDef {
        kind: "dev-atmega128",
        name: "ATmega128 development board",
        category: Category::Boards,
        width: 340.0,
        height: 100.0,
        pins: two_rows(
            &[
                "PA0", "PA1", "PA2", "PA3", "PA4", "PA5", "PA6", "PA7", "PB0", "PB1", "PB2", "PB3",
                "PB4", "PB5", "PB6", "PB7", "PC0", "PC1", "PC2", "PC3", "PC4", "PC5", "PC6", "PC7",
                "5V", "GND.1",
            ],
            &[
                "PD0", "PD1", "PD2", "PD3", "PD4", "PD5", "PD6", "PD7", "PE0", "PE1", "PE2", "PE3",
                "PE4", "PE5", "PE6", "PE7", "PF0", "PF1", "PF2", "PF3", "PF4", "PF5", "PF6", "PF7",
                "PG0", "PG1", "PG2", "PG3", "PG4", "RESET", "GND.2",
            ],
            20.0,
            5.0,
            95.0,
        ),
        joined: vec![vec!["GND.1", "GND.2"]],
        breadboard_friendly: true,
    });

    // ---- Microcontroller chips ----
    // 8051 family in a 40-pin DIP, 0.6 inch wide: pin 1 is bottom left,
    // pins 21..40 run right to left along the top.
    for (kind, name) in [
        ("at89c51", "AT89C51"),
        ("at89c52", "AT89C52"),
        ("at89s51", "AT89S51"),
        ("at89s52", "AT89S52"),
    ] {
        parts.push(PartDef {
            kind,
            name,
            category: Category::Chips,
            width: 200.0,
            height: 70.0,
            pins: two_rows(
                &[
                    "VCC", "P0.0", "P0.1", "P0.2", "P0.3", "P0.4", "P0.5", "P0.6", "P0.7", "EA",
                    "ALE", "PSEN", "P2.7", "P2.6", "P2.5", "P2.4", "P2.3", "P2.2", "P2.1", "P2.0",
                ],
                &[
                    "P1.0", "P1.1", "P1.2", "P1.3", "P1.4", "P1.5", "P1.6", "P1.7", "RST", "P3.0",
                    "P3.1", "P3.2", "P3.3", "P3.4", "P3.5", "P3.6", "P3.7", "XTAL2", "XTAL1",
                    "GND",
                ],
                5.0,
                5.0,
                65.0,
            ),
            joined: Vec::new(),
            breadboard_friendly: true,
        });
    }

    // ATmega8 in a 28-pin DIP, 0.3 inch wide.
    parts.push(PartDef {
        kind: "atmega8",
        name: "ATmega8",
        category: Category::Chips,
        width: 140.0,
        height: 40.0,
        pins: two_rows(
            &[
                "PC5", "PC4", "PC3", "PC2", "PC1", "PC0", "GND.2", "AREF", "AVCC", "PB5", "PB4",
                "PB3", "PB2", "PB1",
            ],
            &[
                "RESET", "PD0", "PD1", "PD2", "PD3", "PD4", "VCC", "GND.1", "PB6", "PB7", "PD5",
                "PD6", "PD7", "PB0",
            ],
            5.0,
            5.0,
            35.0,
        ),
        joined: vec![vec!["GND.1", "GND.2"]],
        breadboard_friendly: true,
    });
    // ATmega16 and ATmega32 in a 40-pin DIP, 0.6 inch wide.
    for (kind, name) in [("atmega16", "ATmega16"), ("atmega32", "ATmega32")] {
        parts.push(PartDef {
            kind,
            name,
            category: Category::Chips,
            width: 200.0,
            height: 70.0,
            pins: two_rows(
                &[
                    "PA0", "PA1", "PA2", "PA3", "PA4", "PA5", "PA6", "PA7", "AREF", "GND.2",
                    "AVCC", "PC7", "PC6", "PC5", "PC4", "PC3", "PC2", "PC1", "PC0", "PD7",
                ],
                &[
                    "PB0", "PB1", "PB2", "PB3", "PB4", "PB5", "PB6", "PB7", "RESET", "VCC",
                    "GND.1", "XTAL2", "XTAL1", "PD0", "PD1", "PD2", "PD3", "PD4", "PD5", "PD6",
                ],
                5.0,
                5.0,
                65.0,
            ),
            joined: vec![vec!["GND.1", "GND.2"]],
            breadboard_friendly: true,
        });
    }
    // ATmega128 (64-pin TQFP) on an adapter board with two rows of 32 pins,
    // 0.9 inch apart: pin 1 is bottom left, pins 33..64 run right to left
    // along the top.
    parts.push(PartDef {
        kind: "atmega128",
        name: "ATmega128",
        category: Category::Chips,
        width: 320.0,
        height: 100.0,
        pins: two_rows(
            &[
                "AVCC", "GND.3", "AREF", "PF0", "PF1", "PF2", "PF3", "PF4", "PF5", "PF6", "PF7",
                "GND.2", "VCC.2", "PA0", "PA1", "PA2", "PA3", "PA4", "PA5", "PA6", "PA7", "PG2",
                "PC7", "PC6", "PC5", "PC4", "PC3", "PC2", "PC1", "PC0", "PG1", "PG0",
            ],
            &[
                "PEN", "PE0", "PE1", "PE2", "PE3", "PE4", "PE5", "PE6", "PE7", "PB0", "PB1", "PB2",
                "PB3", "PB4", "PB5", "PB6", "PB7", "PG3", "PG4", "RESET", "VCC.1", "GND.1",
                "XTAL2", "XTAL1", "PD0", "PD1", "PD2", "PD3", "PD4", "PD5", "PD6", "PD7",
            ],
            5.0,
            5.0,
            95.0,
        ),
        joined: vec![vec!["GND.1", "GND.2", "GND.3"], vec!["VCC.1", "VCC.2"]],
        breadboard_friendly: true,
    });

    // ---- Logic ----
    parts.push(simple(
        "npn",
        "Transistor NPN",
        Category::Logic,
        30.0,
        30.0,
        row(&["E", "B", "C"], 5.0, 30.0, P),
    ));
    parts.push(simple(
        "pnp",
        "Transistor PNP",
        Category::Logic,
        30.0,
        30.0,
        row(&["E", "B", "C"], 5.0, 30.0, P),
    ));
    parts.push(simple(
        "74hc595",
        "74HC595",
        Category::Logic,
        80.0,
        40.0,
        two_rows(
            &["VCC", "Q0", "DS", "OE", "STCP", "SHCP", "MR", "Q7S"],
            &["Q1", "Q2", "Q3", "Q4", "Q5", "Q6", "Q7", "GND"],
            5.0,
            5.0,
            35.0,
        ),
    ));

    parts
}

/// Looks up one part by its kind.
pub fn find(kind: &str) -> Option<PartDef> {
    catalogue().into_iter().find(|p| p.kind == kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_boards_are_present() {
        let boards: Vec<_> = catalogue()
            .into_iter()
            .filter(|p| p.category == Category::Boards)
            .map(|p| p.kind)
            .collect();
        assert_eq!(
            boards,
            [
                "arduino-uno",
                "arduino-uno-smd",
                "arduino-nano",
                "arduino-mega",
                "esp32-devkit",
                "esp8266-nodemcu",
                "pico-w",
                "dev-8051",
                "dev-atmega8",
                "dev-atmega16",
                "dev-atmega128"
            ]
        );
    }

    #[test]
    fn kinds_and_pin_names_are_unique() {
        let all = catalogue();
        let mut kinds: Vec<_> = all.iter().map(|p| p.kind).collect();
        kinds.sort_unstable();
        kinds.dedup();
        assert_eq!(kinds.len(), all.len());
        for p in &all {
            let mut names: Vec<_> = p.pins.iter().map(|x| x.name.as_str()).collect();
            names.sort_unstable();
            let n = names.len();
            names.dedup();
            assert_eq!(n, names.len(), "{} has duplicate pin names", p.kind);
        }
    }

    #[test]
    fn joined_groups_name_real_pins() {
        for p in catalogue() {
            for group in &p.joined {
                for name in group {
                    assert!(
                        p.pins.iter().any(|x| x.name == *name),
                        "{} joins unknown pin {name}",
                        p.kind
                    );
                }
            }
        }
    }

    #[test]
    fn breadboard_parts_sit_on_the_hole_grid() {
        for p in catalogue().into_iter().filter(|p| p.breadboard_friendly) {
            let first = &p.pins[0];
            for q in &p.pins {
                let dx = (q.x - first.x) / P;
                let dy = (q.y - first.y) / P;
                assert!(
                    (dx - dx.round()).abs() < 1e-3 && (dy - dy.round()).abs() < 1e-3,
                    "{} pin {} is off the 0.1 inch grid",
                    p.kind,
                    q.name
                );
            }
        }
    }

    #[test]
    fn boards_have_real_pin_counts() {
        let count = |k: &str| find(k).map(|p| p.pins.len()).unwrap_or(0);
        assert_eq!(count("arduino-nano"), 30);
        assert_eq!(count("esp32-devkit"), 30);
        assert_eq!(count("esp8266-nodemcu"), 30);
        assert_eq!(count("pico-w"), 40);
        assert_eq!(count("arduino-uno"), 31);
        assert_eq!(count("arduino-mega"), 31 + 8 + 8 + 2 + 36);
    }

    #[test]
    fn nano_straddles_the_channel() {
        // Rows d and h are 0.6 inch apart.
        let nano = find("arduino-nano");
        let ys: Vec<f32> = nano
            .map(|p| p.pins.iter().map(|q| q.y).collect())
            .unwrap_or_default();
        let min = ys.iter().cloned().fold(f32::MAX, f32::min);
        let max = ys.iter().cloned().fold(f32::MIN, f32::max);
        assert_eq!(max - min, 60.0);
    }
}
