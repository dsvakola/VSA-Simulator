//! MicroPython's error messages in plain words. Beginners read "A colon : is
//! missing at the end of this line" instead of "SyntaxError: invalid syntax";
//! Python's own words are shown below, since teachers and web pages use them.

/// A mistake that stopped a MicroPython program.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mistake {
    /// The line in the student's program, from 1 (0 if there is none).
    pub line: u32,
    /// The place in that line, from 1 (0 for the whole line).
    pub column: u32,
    /// In plain words.
    pub message: String,
    /// Python's own words.
    pub detail: String,
    /// The program could not even start: it is not written as Python needs it.
    pub unreadable: bool,
}

/// Names that are always there.
const BUILT_IN: [&str; 40] = [
    "print",
    "input",
    "range",
    "len",
    "int",
    "float",
    "str",
    "bool",
    "abs",
    "min",
    "max",
    "sum",
    "round",
    "list",
    "dict",
    "tuple",
    "set",
    "sorted",
    "reversed",
    "enumerate",
    "zip",
    "map",
    "filter",
    "open",
    "chr",
    "ord",
    "hex",
    "bin",
    "type",
    "isinstance",
    "bytes",
    "bytearray",
    "pow",
    "divmod",
    "any",
    "all",
    "True",
    "False",
    "None",
    "Exception",
];

/// Names that must be imported first, by the module that has them.
const MEMBERS: [(&str, &[&str]); 9] = [
    (
        "machine",
        &[
            "Pin",
            "PWM",
            "ADC",
            "I2C",
            "SoftI2C",
            "SPI",
            "SoftSPI",
            "UART",
            "Timer",
            "RTC",
            "WDT",
            "reset",
            "freq",
            "unique_id",
            "time_pulse_us",
            "deepsleep",
            "lightsleep",
        ],
    ),
    (
        "time",
        &[
            "sleep",
            "sleep_ms",
            "sleep_us",
            "ticks_ms",
            "ticks_us",
            "ticks_diff",
            "ticks_add",
            "time",
            "localtime",
            "gmtime",
        ],
    ),
    (
        "random",
        &[
            "randint",
            "random",
            "choice",
            "randrange",
            "uniform",
            "seed",
        ],
    ),
    (
        "math",
        &[
            "sin", "cos", "tan", "pi", "sqrt", "floor", "ceil", "radians", "degrees", "log",
        ],
    ),
    ("dht", &["DHT11", "DHT22"]),
    ("neopixel", &["NeoPixel"]),
    ("ssd1306", &["SSD1306_I2C"]),
    ("i2c_lcd", &["I2cLcd"]),
    ("network", &["WLAN"]),
];

/// Other modules that can be imported.
const MODULES: [&str; 20] = [
    "machine",
    "time",
    "utime",
    "math",
    "random",
    "dht",
    "neopixel",
    "network",
    "ssd1306",
    "lcd_api",
    "i2c_lcd",
    "machine_i2c_lcd",
    "framebuf",
    "onewire",
    "ds18x20",
    "json",
    "os",
    "sys",
    "gc",
    "struct",
];

/// What a pin and the other things of a board can do.
const METHODS: [&str; 34] = [
    "value",
    "on",
    "off",
    "toggle",
    "high",
    "low",
    "init",
    "irq",
    "freq",
    "duty",
    "duty_u16",
    "duty_ns",
    "deinit",
    "read",
    "read_u16",
    "read_uv",
    "atten",
    "width",
    "scan",
    "writeto",
    "readfrom",
    "measure",
    "temperature",
    "humidity",
    "fill",
    "text",
    "show",
    "pixel",
    "putstr",
    "clear",
    "move_to",
    "write",
    "append",
    "format",
];

/// Arduino words, and what they are in MicroPython.
const ARDUINO: [(&str, &str); 16] = [
    ("delay", "time.sleep_ms(1000), with import time at the top"),
    (
        "delayMicroseconds",
        "time.sleep_us(10), with import time at the top",
    ),
    (
        "pinMode",
        "led = Pin(15, Pin.OUT), with from machine import Pin at the top",
    ),
    ("digitalWrite", "led.value(1), after led = Pin(15, Pin.OUT)"),
    (
        "digitalRead",
        "button.value(), after button = Pin(14, Pin.IN, Pin.PULL_UP)",
    ),
    (
        "analogRead",
        "pot.read_u16(), with ADC from the module machine",
    ),
    (
        "analogWrite",
        "PWM from the module machine, for example led.duty_u16(30000)",
    ),
    ("millis", "time.ticks_ms(), with import time at the top"),
    ("micros", "time.ticks_us(), with import time at the top"),
    ("Serial", "print()"),
    ("HIGH", "1"),
    ("LOW", "0"),
    ("OUTPUT", "Pin.OUT"),
    ("INPUT", "Pin.IN"),
    (
        "INPUT_PULLUP",
        "Pin.PULL_UP, for example Pin(14, Pin.IN, Pin.PULL_UP)",
    ),
    ("String", "str"),
];

/// Words that start a block, so that their line ends with a colon.
const BLOCKS: [&str; 11] = [
    "if", "elif", "else", "for", "while", "def", "class", "try", "except", "finally", "with",
];

// ---------- Reading the program ----------

/// One line of the program.
#[derive(Debug)]
struct Line<'a> {
    text: &'a str,
    /// The line without comments and with the insides of its texts blanked out.
    code: String,
    /// It carries on a bracket or a long text of the line above.
    goes_on: bool,
    /// A text of this line has no closing quote.
    open_quote: Option<char>,
    /// The brackets that are open at its end: the sign and its line from 1.
    open: Vec<(char, usize)>,
    /// The first closing bracket that has no opening one.
    extra: Option<char>,
}

impl Line<'_> {
    fn indent(&self) -> usize {
        self.text.len() - self.text.trim_start().len()
    }

    /// How far the line is indented, with a tab going to the next multiple of 8.
    fn depth(&self) -> usize {
        self.text[..self.indent()].chars().fold(
            0,
            |n, c| {
                if c == '\t' {
                    (n / 8 + 1) * 8
                } else {
                    n + 1
                }
            },
        )
    }

    fn first_word(&self) -> &str {
        let t = self.code.trim_start();
        &t[..t
            .find(|c: char| !(c.is_alphanumeric() || c == '_'))
            .unwrap_or(t.len())]
    }

    fn is_code(&self) -> bool {
        !self.goes_on && !self.code.trim().is_empty()
    }

    /// The place of a whole word in the line, from 1.
    fn column_of(&self, word: &str) -> u32 {
        let is_name = |c: char| c.is_alphanumeric() || c == '_';
        self.text
            .match_indices(word)
            .find(|(i, w)| {
                !self.text[..*i].ends_with(is_name)
                    && !self.text[i + w.len()..].starts_with(is_name)
                    // Not inside a text or a comment.
                    && self.code.get(*i..*i + w.len()) == Some(*w)
            })
            .map_or(0, |(i, _)| self.text[..i].encode_utf16().count() as u32 + 1)
    }
}

fn read(code: &str) -> Vec<Line<'_>> {
    let mut lines = Vec::new();
    let mut open: Vec<(char, usize)> = Vec::new();
    // The quote of a long text """ that goes on.
    let mut long: Option<char> = None;
    for (n, text) in code.lines().enumerate() {
        let goes_on = long.is_some() || !open.is_empty();
        let mut line = Line {
            text,
            code: String::with_capacity(text.len()),
            goes_on,
            open_quote: None,
            open: Vec::new(),
            extra: None,
        };
        let mut short: Option<char> = None;
        let mut rest = text;
        while let Some(c) = rest.chars().next() {
            let mut size = c.len_utf8();
            let mut keep = false;
            match (long, short) {
                (Some(q), _) => {
                    if c == '\\' {
                        size += rest[size..].chars().next().map_or(0, char::len_utf8);
                    } else if rest.starts_with(&q.to_string().repeat(3)) {
                        size = 3;
                        long = None;
                    }
                }
                (None, Some(q)) => {
                    if c == '\\' {
                        size += rest[size..].chars().next().map_or(0, char::len_utf8);
                    } else if c == q {
                        short = None;
                        keep = true;
                    }
                }
                (None, None) => match c {
                    '#' => {
                        line.code.push_str(&" ".repeat(rest.len()));
                        break;
                    }
                    '"' | '\'' if rest.starts_with(&c.to_string().repeat(3)) => {
                        size = 3;
                        long = Some(c);
                    }
                    '"' | '\'' => {
                        short = Some(c);
                        keep = true;
                    }
                    '(' | '[' | '{' => {
                        open.push((c, n + 1));
                        keep = true;
                    }
                    ')' | ']' | '}' => {
                        if open.pop().is_none() && line.extra.is_none() {
                            line.extra = Some(c);
                        }
                        keep = true;
                    }
                    _ => keep = true,
                },
            }
            if keep {
                line.code.push_str(&rest[..size]);
            } else {
                line.code.push_str(&" ".repeat(size));
            }
            rest = &rest[size..];
        }
        line.open_quote = short;
        line.open.clone_from(&open);
        lines.push(line);
    }
    lines
}

// ---------- Spelling ----------

/// How many letters must change to get from one word to the other (two letters
/// that changed places count as one).
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    d[0] = (0..=b.len()).collect();
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = v;
        }
    }
    d[a.len()][b.len()]
}

/// The known word that was most likely meant.
fn nearest<'a>(word: &str, known: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let most = match word.chars().count() {
        0..=2 => 0,
        3..=4 => 1,
        _ => 2,
    };
    let small = word.to_lowercase();
    known
        .into_iter()
        .filter(|k| *k != word)
        .map(|k| (distance(&small, &k.to_lowercase()), k))
        .filter(|(d, _)| *d <= most)
        .min_by_key(|(d, _)| *d)
        .map(|(_, k)| k)
}

/// "Did you mean", or a word about capital letters if that is the only difference.
fn mean(name: &str, better: &str) -> String {
    if better.eq_ignore_ascii_case(name) {
        format!(
            "'{name}' is not known. Write it as {better}: capital and small letters are different."
        )
    } else {
        format!("'{name}' is not known here. Did you mean {better}?")
    }
}

/// Names that the program itself makes: variables, functions and imports.
fn own_names<'a>(lines: &'a [Line]) -> Vec<&'a str> {
    let is_name = |w: &str| {
        w.starts_with(|c: char| c.is_alphabetic() || c == '_')
            && w.chars().all(|c| c.is_alphanumeric() || c == '_')
    };
    let mut out = Vec::new();
    for l in lines {
        let t = l.code.trim();
        let left = match t.split_once('=') {
            Some((a, b)) if !b.starts_with('=') => a.trim_end_matches(['+', '-', '*', '/', ' ']),
            _ => "",
        };
        out.extend(left.split(',').map(str::trim).filter(|w| is_name(w)));
        if let Some(rest) = t
            .strip_prefix("def ")
            .or_else(|| t.strip_prefix("class "))
            .or_else(|| t.strip_prefix("for "))
        {
            let end = rest
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            out.push(&rest[..end]);
        }
        if let Some((_, list)) = t.split_once("import ") {
            out.extend(list.split([',', ' ']).filter(|w| is_name(w) && *w != "as"));
        }
    }
    out
}

// ---------- The mistakes ----------

/// What a line of the program needs that Python cannot read.
struct Found {
    /// From 1.
    line: usize,
    column: u32,
    text: String,
}

fn found(line: usize, text: impl Into<String>) -> Option<Found> {
    Some(Found {
        line,
        column: 0,
        text: text.into(),
    })
}

/// How an opening bracket is closed.
fn closing(c: char) -> char {
    match c {
        '(' => ')',
        '[' => ']',
        _ => '}',
    }
}

/// Looks for the cause of "invalid syntax" at line `n` and just above it.
fn unreadable(lines: &[Line], n: usize, both: bool) -> Option<Found> {
    let at = |n: usize| n.checked_sub(1).and_then(|i| lines.get(i));
    let line = at(n)?;
    let t = line.code.trim();
    let word = line.first_word();
    // Code for the Arduino IDE.
    let foreign = |l: &Line| {
        let t = l.code.trim();
        [
            "void ",
            "int ",
            "float ",
            "char ",
            "byte ",
            "const ",
            "long ",
            "unsigned ",
        ]
        .iter()
        .any(|w| t.starts_with(w))
            || (t.ends_with('{') && !t.contains('=') && !t.contains('('))
            || (t.ends_with('{') && t.contains(')'))
            || t.starts_with("//")
    };
    if foreign(line) {
        let more = if both {
            " This board can run both: choose the Language above the code."
        } else {
            " This board runs MicroPython."
        };
        return found(
            n,
            format!("This is written for the Arduino IDE (C++), not in Python.{more}"),
        );
    }
    if let Some(q) = line.open_quote {
        return found(
            n,
            format!("The text is not closed: a {q} is missing. A text starts and ends with the same sign, in one line."),
        );
    }
    // A bracket that was opened above and never closed.
    let above = lines[..n - 1].iter().rposition(Line::is_code);
    if line.goes_on || line.open.iter().any(|b| b.1 == n) {
        if let Some(&(c, from)) = line.open.first().or_else(|| {
            above
                .and_then(|i| lines[..n - 1][i..].last())
                .and_then(|l| l.open.first())
        }) {
            return found(
                from,
                format!("A closing bracket {} is missing in this line.", closing(c)),
            );
        }
    }
    if let Some(c) = line.extra {
        return found(n, format!("There is one {c} too many in this line."));
    }
    // The line after "for …:" is not indented.
    if let Some(i) = above {
        let up = &lines[i];
        if up.code.trim_end().ends_with(':') && line.depth() <= up.depth() && !line.goes_on {
            return found(
                n,
                format!(
                    "This line belongs to line {} above it: start it with four spaces more.",
                    i + 1
                ),
            );
        }
    }
    if t.starts_with("else if ") || t.starts_with("elseif ") {
        return found(n, "Python writes else if as one word: elif");
    }
    if BLOCKS.contains(&word) {
        if !t.contains(':') {
            return found(n, "A colon : is missing at the end of this line.");
        }
        if matches!(word, "else" | "elif" | "except" | "finally") {
            let needs = if matches!(word, "else" | "elif") {
                "if"
            } else {
                "try"
            };
            let same = lines[..n - 1]
                .iter()
                .rev()
                .filter(|l| l.is_code())
                .find(|l| l.depth() <= line.depth());
            let fits = same.is_some_and(|l| {
                l.depth() == line.depth()
                    && matches!(
                        l.first_word(),
                        "if" | "elif" | "for" | "while" | "try" | "except"
                    )
            });
            if !fits {
                return found(
                    n,
                    format!("This {word} has no {needs} that belongs to it. Both must start at the same place in their lines."),
                );
            }
        }
    }
    if matches!(word, "if" | "elif" | "while") {
        let b = t.as_bytes();
        let single = (1..b.len().saturating_sub(1)).any(|i| {
            b[i] == b'='
                && b[i + 1] != b'='
                && !matches!(b[i - 1], b'=' | b'<' | b'>' | b'!' | b':')
        });
        if single {
            return found(
                n,
                "A single = puts a value into the variable. To compare two values, write ==.",
            );
        }
    }
    if t.contains("++") || t.contains("--") {
        return found(n, "Python has no ++ and no --. Write x += 1 or x -= 1.");
    }
    if t.contains("&&") || t.contains("||") {
        return found(n, "Python writes these signs as words: and, or, not.");
    }
    if word == "print" && !t[5..].trim_start().starts_with('(') {
        return found(n, "The brackets of print are missing: print(\"hello\")");
    }
    if t.contains('=')
        && t.split('=')
            .next()
            .is_some_and(|l| l.trim().contains(' ') && !l.contains(['(', '[', ',', '"', '\'']))
    {
        return found(
            n,
            "A name cannot have a space in it. Use _ instead, for example my_led.",
        );
    }
    if word.is_empty() && t.starts_with(|c: char| c.is_ascii_digit()) {
        return found(n, "A name must start with a letter, not with a digit.");
    }
    let odd = t.chars().find(|c| !c.is_ascii() && !c.is_alphabetic());
    if let Some(c) = odd {
        return found(
            n,
            format!("The sign {c} cannot be used in code. It often comes with text copied from a web page: delete it and type it on the keyboard."),
        );
    }
    None
}

/// Finds the line whose start does not stand under a line above it.
fn uneven(lines: &[Line]) -> Option<(usize, bool)> {
    let mut levels = vec![0usize];
    let mut block = false;
    for (i, l) in lines.iter().enumerate() {
        if !l.is_code() {
            continue;
        }
        let d = l.depth();
        let top = levels.last().copied().unwrap_or(0);
        if d > top {
            if !block {
                return Some((i + 1, true));
            }
            levels.push(d);
        } else {
            while levels.last().is_some_and(|&t| t > d) {
                levels.pop();
            }
            if levels.last() != Some(&d) {
                return Some((i + 1, false));
            }
        }
        block = l.code.trim_end().ends_with(':');
    }
    None
}

fn indentation(lines: &[Line], n: usize) -> Option<Found> {
    let start = |l: &Line| l.text[..l.indent()].to_string();
    let tabs = lines.iter().any(|l| l.is_code() && start(l).contains('\t'));
    let spaces = lines.iter().any(|l| l.is_code() && start(l).contains(' '));
    let (at, deeper) = uneven(lines).unwrap_or((n, true));
    let text = if tabs && spaces {
        "Some lines start with tabs and others with spaces, so they do not stand under each other. Press Tidy to straighten them."
    } else if deeper {
        "This line starts too far to the right. Only the lines below a line that ends with a colon : are moved in."
    } else {
        "The start of this line does not stand under any line above it. Lines that belong together start at the same place."
    };
    found(at, text)
}

/// Names that Python does not know.
fn unknown_name(name: &str, lines: &[Line]) -> String {
    match name {
        "true" => return mean(name, "True"),
        "false" => return mean(name, "False"),
        "null" | "NULL" | "nil" | "none" => return "Python writes this as None.".into(),
        _ => {}
    }
    if name.contains(['“', '”', '‘', '’', '„']) {
        return "These quotes “ ” come from a text program or a web page. Type the straight ones on the keyboard: \" \"".into();
    }
    if let Some((_, py)) = ARDUINO.iter().find(|(a, _)| *a == name) {
        return format!("'{name}' is from the Arduino IDE. In MicroPython, use {py}");
    }
    if let Some((module, _)) = MEMBERS.iter().find(|(_, list)| list.contains(&name)) {
        return format!("'{name}' is not known yet. Add this line at the top of the code: from {module} import {name}");
    }
    if MODULES.contains(&name) {
        return format!(
            "'{name}' is not known yet. Add this line at the top of the code: import {name}"
        );
    }
    let own = own_names(lines);
    let names = own
        .into_iter()
        .chain(BUILT_IN)
        .chain(MEMBERS.iter().flat_map(|(_, l)| l.iter().copied()))
        .chain(MODULES);
    match nearest(name, names) {
        Some(better) => mean(name, better),
        None => format!(
            "'{name}' is not known here. Give it a value above this line, or check its spelling. A text needs quotes: \"{name}\""
        ),
    }
}

fn unknown_module(name: &str) -> String {
    match name {
        "RPi" | "gpiozero" | "pigpio" | "smbus" | "smbus2" | "wiringpi" => {
            return format!("'{name}' is for the Raspberry Pi computer. On this board, use from machine import Pin");
        }
        "numpy" | "pandas" | "matplotlib" | "cv2" | "tkinter" | "serial" | "pygame" => {
            return format!("'{name}' is for Python on a computer. This board does not have it.");
        }
        _ => {}
    }
    match nearest(name, MODULES) {
        Some(better) => format!("There is no module '{name}'. Did you mean {better}?"),
        None => format!("This board has no module '{name}'. Check its spelling."),
    }
}

/// Something after a dot that does not exist.
fn unknown_member(owner: &str, name: &str, line: Option<&Line>) -> String {
    if owner == "NoneType" {
        return format!("The name before .{name} has no value (None). Often a function that gives nothing back was used.");
    }
    // The module's name stands before the dot.
    let module = line
        .and_then(|l| {
            l.code
                .find(&format!(".{name}"))
                .map(|i| l.code[..i].to_string())
        })
        .and_then(|l| {
            l.rsplit(|c: char| !(c.is_alphanumeric() || c == '_'))
                .next()
                .map(str::to_string)
        })
        .unwrap_or_default();
    let better = if owner == "module" {
        MEMBERS
            .iter()
            .find(|(m, _)| *m == module.trim_start_matches('u'))
            .and_then(|(_, l)| nearest(name, l.iter().copied()))
    } else {
        nearest(name, METHODS)
    };
    let place = if owner == "module" && !module.is_empty() {
        format!("The module {module}")
    } else {
        format!("A thing of the kind {owner}")
    };
    match better {
        Some(b) if b.eq_ignore_ascii_case(name) => format!(
            "'{name}' is not known here. Write it as {b}: capital and small letters are different."
        ),
        Some(b) => format!("'{name}' is not known here. Did you mean {b}?"),
        None => format!("{place} has nothing called '{name}'. Check the spelling after the dot."),
    }
}

/// The pins that a board has, for a wrong pin number.
fn pins_of(kind: &str) -> &'static str {
    match kind {
        "esp32-devkit" => "Use a GPIO number of the ESP32: the number after the D beside the pin, for example Pin(15) for D15.",
        "esp8266-nodemcu" => "Use the GPIO number, not the D number: D1 is 5, D2 is 4, D5 is 14, D6 is 12, D7 is 13, D0 is 16.",
        _ => "Use a number from 0 to 28 for GP0 to GP28, or \"LED\" for the light on the board.",
    }
}

fn analog_pins_of(kind: &str) -> &'static str {
    match kind {
        "esp32-devkit" => {
            "This pin cannot measure a voltage. Use one of 32, 33, 34, 35, 36 and 39."
        }
        "esp8266-nodemcu" => "Only the pin A0 can measure a voltage: ADC(0)",
        _ => "This pin cannot measure a voltage. Use 26, 27 or 28 (GP26 to GP28).",
    }
}

/// Text between the first two single quotes of a message, and the next two.
fn quoted(m: &str) -> (&str, &str) {
    let mut q = m.split('\'').skip(1).step_by(2);
    (q.next().unwrap_or(""), q.next().unwrap_or(""))
}

fn types(m: &str) -> Option<String> {
    let (first, second) = quoted(m);
    let has = |s: &str| m.contains(s);
    let text = if has("unsupported type") {
        let op = m
            .split("__")
            .nth(1)
            .map_or("", |o| o.trim_start_matches('r'));
        if first == "NoneType" || second == "NoneType" {
            "One of these values is empty (None). Often a function that gives nothing back was used."
        } else if op == "add" && (first == "str" || second == "str") {
            "A text and a number cannot be added. Write str( ) around the number, or put a comma between them in print."
        } else if first == "str" || second == "str" {
            "One of these values is a text, not a number. Change it with int( ) or float( )."
        } else {
            return Some(format!(
                "These two kinds of values do not work together here: {first} and {second}."
            ));
        }
    } else if has("positional argument") || has("argument num/types mismatch") {
        let numbers: Vec<u32> = m
            .split(|c: char| !c.is_ascii_digit())
            .filter_map(|w| w.parse().ok())
            .collect();
        match numbers[..] {
            [want, got] if got < want => "There are too few values in the brackets.",
            [want, got] if got > want => "There are too many values in the brackets.",
            _ if has("missing") => "There are too few values in the brackets.",
            _ if has("extra") => "There are too many values in the brackets.",
            _ => "The values in the brackets do not fit.",
        }
    } else if has("keyword argument") {
        "One of the names before a = in the brackets is not known here. Check their spelling."
    } else if has("can't convert") && has("to str") {
        "A text and a number cannot be joined. Write str( ) around the number."
    } else if has("can't convert float to int") {
        "A whole number is needed here, not one with a point. Write int( ) around it."
    } else if has("can't convert str to") {
        "A number is needed here, but this is a text. Leave out the quotes, or change it with int( ) or float( )."
    } else if has("can't convert") {
        "A number is needed here, but this is something else."
    } else if has("isn't callable") {
        return Some(match first {
            "int" | "float" | "str" | "list" | "dict" | "tuple" | "bool" | "NoneType" => {
                "This name is a value, not a function, so no brackets ( ) can follow it. Often a variable has the same name as a function.".into()
            }
            _ => format!("A thing of the kind {first} is not a function, so no brackets ( ) can follow it."),
        });
    } else if has("isn't iterable") {
        "This is a single value, but a list is needed here. To count in a for loop, write range( ) around the number."
    } else if has("isn't subscriptable") || has("doesn't support item") {
        "This is not a list, so no square brackets [ ] can follow it."
    } else {
        return None;
    };
    Some(text.into())
}

fn values(kind_of: &str, m: &str, board: &str, code: &str) -> Option<String> {
    let has = |s: &str| m.contains(s);
    let text = match kind_of {
        "ValueError" => {
            if has("ADC") || has("invalid Pin for") {
                analog_pins_of(board)
            } else if has("SCL") || has("SDA") {
                match board {
                    "pico-w" => "This pin cannot be used for I2C. For I2C(0) use SDA 0, 4, 8, 12, 16 or 20 with the SCL pin right after it; for I2C(1) use SDA 2, 6, 10, 14, 18 or 26.",
                    _ => "This pin cannot be used for I2C.",
                }
            } else if has("invalid pin") || has("pin can only be input") {
                return Some(format!("This board has no such pin. {}", pins_of(board)));
            } else if has("invalid syntax for integer") || has("invalid syntax for number") {
                "This text is not a number, so it cannot be changed into one."
            } else {
                return None;
            }
        }
        "OSError" => {
            if has("ENOENT") {
                "There is no such file on the board."
            } else if ["EIO", "ENODEV", "ETIMEDOUT", "Errno 5", "Errno 19", "Errno 110", "Errno 116"]
                .iter()
                .any(|e| has(e))
            {
                if code.contains("dht.DHT") || code.contains("DHT11(") {
                    "The DHT11 does not answer. Check its three wires, and that the pin number in the code is the pin of its data wire."
                } else {
                    "The part on the I2C wires does not answer. Check SDA and SCL, VCC and GND, and its address (often 0x27 for an LCD and 0x3C for an OLED)."
                }
            } else {
                return None;
            }
        }
        "IndexError" => "The list has no item with this number. The first item has number 0, so the last one is one less than the length.",
        "KeyError" => "There is no entry with this name in the dictionary.",
        "ZeroDivisionError" => "A number cannot be divided by 0.",
        "MemoryError" => "The board has no memory left. Use shorter lists and texts.",
        "RuntimeError" if has("recursion") => "A function calls itself again and again, without an end.",
        _ => return None,
    };
    Some(text.into())
}

/// Explains the error text of a program that stopped. `board` is the board's
/// kind: pin numbers differ.
pub fn explain(error: &str, code: &str, board: &str) -> Option<Mistake> {
    let last = error.lines().map(str::trim).rfind(|l| !l.is_empty())?;
    // The last place in the student's own program: the lines after it are in
    // the drivers.
    let named = error
        .lines()
        .rev()
        .find_map(|l| l.trim().strip_prefix("File \"<stdin>\", line "))
        .and_then(|l| l.split(',').next()?.trim().parse::<usize>().ok())
        .unwrap_or(0);
    let lines = read(code);
    let line = named.checked_sub(1).and_then(|i| lines.get(i));
    let (kind_of, m) = last
        .split_once(':')
        .map_or((last, ""), |(k, m)| (k, m.trim()));
    let (first, second) = quoted(m);
    let both = board != "pico-w";
    let mut place = Found {
        line: named,
        column: 0,
        text: String::new(),
    };
    let unreadable = matches!(kind_of, "SyntaxError" | "IndentationError");
    let told = match kind_of {
        "IndentationError" => indentation(&lines, named.max(1)),
        "SyntaxError" if m.contains("outside function") => {
            found(named, "return can only be used inside a function (def). Check how far this line is moved in.")
        }
        "SyntaxError" if m.contains("outside loop") => {
            found(named, "break and continue can only be used inside a loop (for or while). Check how far this line is moved in.")
        }
        "SyntaxError" if m.contains("can't assign") => {
            found(named, "Only a name can stand to the left of = . To compare two values, write ==.")
        }
        "SyntaxError" => {
            // The end of the program can be named when something is open.
            let n = named.min(lines.iter().rposition(Line::is_code).map_or(1, |i| i + 1));
            unreadable_or(&lines, n, both)
        }
        "NameError" => {
            // The condition of a loop is read after the lines inside it.
            let at = (1..=named)
                .rev()
                .find(|n| lines.get(n - 1).is_some_and(|l| l.column_of(first) > 0));
            Some(Found {
                line: at.unwrap_or(named),
                column: at.map_or(0, |n| lines[n - 1].column_of(first)),
                text: unknown_name(first, &lines),
            })
        }
        "ImportError" if m.starts_with("no module") => Some(Found {
            line: named,
            column: line.map_or(0, |l| l.column_of(first)),
            text: unknown_module(first),
        }),
        "ImportError" => {
            let name = m.rsplit(' ').next().unwrap_or("");
            let all = MEMBERS.iter().flat_map(|(_, l)| l.iter().copied());
            Some(Found {
                line: named,
                column: line.map_or(0, |l| l.column_of(name)),
                text: match nearest(name, all) {
                    Some(b) => mean(name, b),
                    None => format!("The module has nothing called '{name}'. Check its spelling."),
                },
            })
        }
        "AttributeError" if !second.is_empty() => Some(Found {
            line: named,
            column: line.map_or(0, |l| l.column_of(second)),
            text: unknown_member(first, second, line),
        }),
        "TypeError" => types(m).and_then(|t| found(named, t)),
        _ => values(kind_of, m, board, code).and_then(|t| found(named, t)),
    };
    if let Some(f) = told {
        place = f;
    }
    let detail = if place.text.is_empty() {
        place.text = last.to_string();
        String::new()
    } else if place.line == named || named == 0 {
        last.to_string()
    } else {
        format!("{last} (at line {named})")
    };
    Some(Mistake {
        line: place.line as u32,
        column: place.column,
        message: place.text,
        detail,
        unreadable,
    })
}

fn unreadable_or(lines: &[Line], n: usize, both: bool) -> Option<Found> {
    unreadable(lines, n, both).or_else(|| {
        found(
            n,
            "Python does not understand this line. Look for a missing sign such as a bracket, a quote or a comma, here and in the line above.",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The line and the plain words for an error at a line of a program.
    fn told(code: &str, line: usize, error: &str) -> (u32, String) {
        let e = format!("Traceback (most recent call last):\n  File \"<stdin>\", line {line}, in <module>\n{error}\n");
        let m = explain(&e, code, "pico-w").expect("a mistake");
        (m.line, m.message)
    }

    fn unreadable_at(code: &str, line: usize) -> (u32, String) {
        told(code, line, "SyntaxError: invalid syntax")
    }

    #[test]
    fn names_that_are_misspelt_or_not_imported() {
        let t = |code: &str, name: &str| {
            told(code, 1, &format!("NameError: name '{name}' isn't defined")).1
        };
        assert_eq!(
            t("prnt(1)", "prnt"),
            "'prnt' is not known here. Did you mean print?"
        );
        assert_eq!(
            t("Print(1)", "Print"),
            "'Print' is not known. Write it as print: capital and small letters are different."
        );
        assert!(t("while true:", "true").contains("True"));
        assert!(t("led = Pin(15)", "Pin").ends_with("from machine import Pin"));
        assert!(t("sleep(1)", "sleep").ends_with("from time import sleep"));
        assert!(t("time.sleep(1)", "time").ends_with("import time"));
        assert!(t("delay(1000)", "delay").contains("time.sleep_ms"));
        assert!(t("print(ledd)\nled = 5", "ledd").ends_with("Did you mean led?"));
        assert!(t("print(“a”)", "“a”").contains("quotes"));
        assert!(t("print(hello)", "hello").contains("\"hello\""));
    }

    #[test]
    fn the_place_of_a_name_is_told() {
        let e = "  File \"<stdin>\", line 2, in <module>\nNameError: name 'x' isn't defined";
        let m = explain(e, "a = 1\nprint(\"x\", xx, x)", "pico-w").expect("a mistake");
        assert_eq!((m.line, m.column), (2, 16));
        assert!(!m.unreadable);
        assert_eq!(m.detail, "NameError: name 'x' isn't defined");
    }

    #[test]
    fn a_name_in_the_condition_of_a_loop() {
        let e = "NameError: name 'true' isn't defined";
        assert_eq!(told("while true:\n    print(1)", 2, e).0, 1);
    }

    #[test]
    fn missing_signs_are_named() {
        let t = |code: &str, line: usize| unreadable_at(code, line);
        assert_eq!(
            t("print(\"a\"", 2),
            (1, "A closing bracket ) is missing in this line.".into())
        );
        assert_eq!(
            t("x = [1, 2\nprint(x)", 2),
            (1, "A closing bracket ] is missing in this line.".into())
        );
        assert_eq!(t("while x:\n    print(i\n    print(2)", 3).0, 2);
        assert!(t("print(\"a)", 1)
            .1
            .starts_with("The text is not closed: a \""));
        assert!(t("print('it's')", 1)
            .1
            .starts_with("The text is not closed: a '"));
        assert!(t("print(1))", 1).1.contains("one ) too many"));
        assert!(t("for i in range(3)\n    print(i)", 1)
            .1
            .starts_with("A colon"));
        assert!(t("else\n    print(i)", 1).1.starts_with("A colon"));
        assert!(t("if x = 5:\n    print(1)", 1).1.ends_with("write ==."));
        assert!(t("print \"a\"", 1).1.starts_with("The brackets of print"));
        assert!(t("x++", 1).1.contains("x += 1"));
        assert!(t("if a && b:\n    pass", 1).1.contains("and, or, not"));
        assert!(t("my led = 5", 1).1.contains("my_led"));
        assert!(t("if a:\n    b()\nelse if c:\n    d()", 3)
            .1
            .contains("elif"));
        assert!(t("x = 5 5", 1).1.starts_with("Python does not understand"));
    }

    #[test]
    fn arduino_code_is_recognised() {
        for code in ["void setup() {\n}", "int x = 5;", "if (x > 5) {\n}"] {
            assert!(unreadable_at(code, 1).1.contains("Arduino IDE"), "{code}");
        }
    }

    #[test]
    fn lines_that_are_moved_in_wrongly() {
        assert_eq!(
            unreadable_at("for i in range(3):\nprint(i)", 2),
            (
                2,
                "This line belongs to line 1 above it: start it with four spaces more.".into()
            )
        );
        let t =
            |code: &str, line: usize, e: &str| told(code, line, &format!("IndentationError: {e}"));
        assert_eq!(t("x = 1\n  y = 2", 2, "unexpected indent").0, 2);
        // MicroPython names the line before this one.
        let odd = t(
            "if a:\n    b()\n  c()",
            2,
            "unindent doesn't match any outer indent level",
        );
        assert_eq!(odd.0, 3);
        assert!(odd.1.contains("does not stand under"));
        assert!(t(
            "if a:\n\tb()\n    c()",
            2,
            "unindent doesn't match any outer indent level"
        )
        .1
        .contains("Tidy"));
        assert!(unreadable_at("print(1)\n    else:\n    print(2)", 2)
            .1
            .contains("has no if"));
    }

    #[test]
    fn values_that_do_not_fit() {
        let t = |e: &str| told("x = 1", 1, e).1;
        assert!(t("TypeError: unsupported types for __add__: 'str', 'int'").contains("str( )"));
        assert!(
            t("TypeError: function takes 1 positional arguments but 0 were given")
                .contains("too few")
        );
        assert!(
            t("TypeError: function takes 1 positional arguments but 2 were given")
                .contains("too many")
        );
        assert!(t("TypeError: can't convert str to float").contains("Leave out the quotes"));
        assert!(t("ValueError: invalid pin").contains("0 to 28"));
        assert!(t("ValueError: Pin doesn't have ADC capabilities").contains("26, 27 or 28"));
        assert!(t("OSError: [Errno 5] EIO").contains("I2C"));
        assert!(t("ZeroDivisionError: divide by zero").contains("divided by 0"));
        // A text that the program itself gives is shown as it is.
        assert_eq!(t("ValueError: my own"), "ValueError: my own");
    }

    #[test]
    fn things_after_a_dot() {
        let t = |code: &str, e: &str| told(code, 1, &format!("AttributeError: {e}")).1;
        assert!(t("led.vlaue(1)", "'Pin' object has no attribute 'vlaue'")
            .ends_with("Did you mean value?"));
        assert!(
            t("led.High()", "'Pin' object has no attribute 'High'").contains("Write it as high")
        );
        assert!(t(
            "time.sleeep(1)",
            "'module' object has no attribute 'sleeep'"
        )
        .ends_with("Did you mean sleep?"));
        assert_eq!(
            t("time.wait(1)", "'module' object has no attribute 'wait'"),
            "The module time has nothing called 'wait'. Check the spelling after the dot."
        );
        assert!(t("x.value()", "'NoneType' object has no attribute 'value'").contains("(None)"));
    }

    #[test]
    fn errors_in_a_driver_point_at_the_students_line() {
        let e = "Traceback (most recent call last):\n  File \"<stdin>\", line 4, in <module>\n  File \"dht.py\", line 1, in measure\nOSError: [Errno 110] ETIMEDOUT";
        let m = explain(
            e,
            "import dht\nfrom machine import Pin\nd = dht.DHT11(Pin(15))\nd.measure()",
            "pico-w",
        )
        .expect("a mistake");
        assert_eq!(m.line, 4);
        assert!(m.message.starts_with("The DHT11 does not answer"));
    }
}
