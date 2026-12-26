//! Error and warning messages from the compiler, in a form the editor can show.

use crate::plain::{self, Site};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

/// One message. `line` and `column` count from 1; 0 means the message has no place
/// in the student's code (a library or the linker).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub line: u32,
    pub column: u32,
    pub message: String,
    /// The compiler's own words, if `message` says it in plain ones.
    pub detail: Option<String>,
}

impl Diagnostic {
    pub fn new(severity: Severity, line: u32, column: u32, message: impl Into<String>) -> Self {
        Diagnostic {
            severity,
            line,
            column,
            message: message.into(),
            detail: None,
        }
    }

    /// An error that has no place in the code.
    pub fn error(message: impl Into<String>) -> Self {
        Diagnostic::new(Severity::Error, 0, 0, message)
    }
}

/// A message as the compiler wrote it.
struct Raw {
    severity: Severity,
    /// The file it is about, if that is not the student's code.
    file: Option<String>,
    line: u32,
    column: u32,
    message: String,
    /// The line of a note that explains it.
    other: u32,
}

/// Reads gcc's output (run with -fdiagnostics-plain-output) for the program
/// `code`, which was compiled as `file`. Errors are kept wherever they are.
/// Warnings are kept only when they are about the student's code and there are
/// plain words for them: the others would only confuse a beginner.
pub fn parse(output: &str, file: &str, code: &str, libraries: &[String]) -> Vec<Diagnostic> {
    let mut raw: Vec<Raw> = Vec::new();
    let mut linking: Vec<Diagnostic> = Vec::new();
    for l in output.lines() {
        let l = l.trim_end();
        if let Some((line, text)) = note(l, file) {
            let about = [
                "to match this",
                "previously d",
                "previous d",
                "first defined here",
            ];
            if let Some(last) = raw.last_mut() {
                if last.other == 0 && about.iter().any(|a| text.contains(a)) {
                    last.other = line;
                }
            }
        } else if let Some(r) = parse_line(l, file) {
            raw.push(r);
        } else if let Some(d) = linker(l) {
            linking.push(d);
        }
    }
    // Mistakes that only follow from another one: names made with a type that is
    // not known, and names with a sign in them that code cannot have.
    let types: Vec<String> = raw
        .iter()
        .filter(|r| r.message.contains("does not name a type"))
        .filter_map(|r| r.message.split('\'').nth(1).map(str::to_string))
        .collect();
    raw.retain(|r| {
        let name = r.message.split('\'').nth(1).unwrap_or("");
        !r.message.contains("was not declared in this scope")
            || !(name.contains("\\U") || types.iter().any(|t| made_with(code, t, name)))
    });
    let mut v: Vec<Diagnostic> = Vec::new();
    for d in raw
        .into_iter()
        .filter_map(|r| in_plain_words(r, code, libraries))
        .chain(linking)
    {
        // The compiler can say the same twice, as a warning and as an error.
        match v
            .iter_mut()
            .find(|e| (e.line, e.column, &e.message) == (d.line, d.column, &d.message))
        {
            Some(e) if d.severity == Severity::Error => e.severity = Severity::Error,
            Some(_) => {}
            None => v.push(d),
        }
    }
    v
}

/// True if the code has a line such as "Servo arm;" that makes `name` with `kind`.
fn made_with(code: &str, kind: &str, name: &str) -> bool {
    code.lines().any(|l| {
        l.trim_start().strip_prefix(kind).is_some_and(|r| {
            r.starts_with(' ')
                && r.split(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .any(|w| w == name)
        })
    })
}

/// Adds the layout mistakes that the compiler said nothing about.
pub fn add_layout_mistakes(d: &mut Vec<Diagnostic>, code: &str) {
    for e in layout_mistakes(code) {
        if !d.iter().any(|o| o.line == e.line) {
            d.push(e);
        }
    }
    d.sort_by_key(|d| d.line);
}

/// Lines that look as if they belong to an if, for or while, but do not: there
/// is a ; right after its brackets, or the braces round its lines are missing.
/// To the compiler both are fine.
pub fn layout_mistakes(code: &str) -> Vec<Diagnostic> {
    let indent = |l: &str| l.len() - l.trim_start().len();
    let lines: Vec<(u32, &str)> = code
        .lines()
        .zip(1..)
        .map(|(l, n)| (n, l.split("//").next().unwrap_or("").trim_end()))
        .filter(|(_, l)| !l.trim().is_empty())
        .collect();
    let word = |l: &str| -> &'static str {
        let t = l.trim_start().trim_start_matches('}').trim_start();
        let first = t.split(|c: char| !c.is_alphanumeric()).next();
        ["if", "for", "while", "else"]
            .into_iter()
            .find(|w| Some(*w) == first)
            .unwrap_or("")
    };
    let whole = |l: &str| l.matches('(').count() == l.matches(')').count();
    let mut found = Vec::new();
    for (i, (n, l)) in lines.iter().enumerate() {
        let w = word(l);
        // "do { } while (x);" ends with a ; too.
        let after_brace = l.trim_start().starts_with('}')
            || (i > 0 && lines[i - 1].1.trim_start().starts_with('}'));
        if w.is_empty() || !whole(l) || (w == "while" && after_brace) {
            continue;
        }
        let next = |k: usize| lines.get(i + k).map_or("", |(_, l)| *l);
        let inside = |l: &str| !l.is_empty() && indent(l) > indent(lines[i].1);
        if l.ends_with(");") && (inside(next(1)) || next(1).trim_start().starts_with('{')) {
            found.push(Diagnostic::new(
                Severity::Warning,
                *n,
                l.chars().count() as u32,
                format!("The ; right after the brackets ends this {w}, so the lines below it do not belong to it. Remove this ;"),
            ));
        } else if (l.ends_with(')') || l.trim_start() == "else")
            && inside(next(1))
            && next(1).ends_with(';')
            && whole(next(1))
            && word(next(1)).is_empty()
            && inside(next(2))
            && indent(next(2)) == indent(next(1))
            && !next(2).trim_start().starts_with(['{', '}', '#'])
        {
            found.push(Diagnostic::new(
                Severity::Warning,
                lines[i + 2].0,
                indent(next(2)) as u32 + 1,
                format!("This line does not belong to the {w} in line {n}: only the first line after it does. Put {{ before those lines and }} after them."),
            ));
        }
    }
    found
}

fn in_plain_words(r: Raw, code: &str, libraries: &[String]) -> Option<Diagnostic> {
    if let Some(name) = r.message.strip_suffix(": No such file or directory") {
        let list = libraries.join(", ");
        return Some(Diagnostic::new(
            r.severity,
            r.line,
            r.column,
            format!("{name} was not found. These libraries are built in: {list}."),
        ));
    }
    if let Some(file) = r.file {
        // "collect2: ld returned 1 exit status" only says that something above went wrong.
        if r.severity == Severity::Warning || r.message.contains("returned 1 exit status") {
            return None;
        }
        return Some(Diagnostic::error(if file.is_empty() {
            r.message
        } else {
            format!("{file}: {}", r.message)
        }));
    }
    let site = Site {
        code,
        line: r.line,
        column: r.column,
        other: r.other,
    };
    let plain = plain::explain(&r.message, &site);
    if plain.is_none() && r.severity == Severity::Warning {
        return None;
    }
    let (line, column) = if plain
        .as_deref()
        .is_some_and(|t| t.contains("the line above"))
    {
        end_of_line_above(code, r.line).unwrap_or((r.line, r.column))
    } else {
        (r.line, r.column)
    };
    let (message, detail) = match plain {
        // The place is now that line itself.
        Some(t) if line != r.line => (t.replace("the line above", "this line"), Some(r.message)),
        Some(t) => (t, Some(r.message)),
        None => (r.message, None),
    };
    Some(Diagnostic {
        severity: r.severity,
        line,
        column,
        message,
        detail,
    })
}

/// The end of the last line with code before `line`, where a sign is missing.
pub(crate) fn end_of_line_above(code: &str, line: u32) -> Option<(u32, u32)> {
    let lines: Vec<&str> = code.lines().take(line.saturating_sub(1) as usize).collect();
    lines.iter().enumerate().rev().find_map(|(i, l)| {
        let l = l.split("//").next().unwrap_or("").trim_end();
        let bare = l.trim();
        (!bare.is_empty() && !bare.ends_with("*/") && !bare.starts_with('#'))
            .then(|| (i as u32 + 1, l.chars().count() as u32 + 1))
    })
}

/// Reads "path:line:col" (the path may hold a drive letter, "C:\\..."). The line
/// and column are 0 if they are not there.
fn place(text: &str) -> (&str, u32, u32) {
    let parts: Vec<&str> = text.rsplitn(3, ':').collect();
    let num = |s: &str| s.parse::<u32>().ok();
    match parts.as_slice() {
        [c, l, p] if num(c).is_some() && num(l).is_some() => {
            (*p, num(l).unwrap_or(0), num(c).unwrap_or(0))
        }
        [l, ..] if num(l).is_some() => (
            text.rsplit_once(':').map_or(text, |x| x.0),
            num(l).unwrap_or(0),
            0,
        ),
        _ => (text, 0, 0),
    }
}

/// A note about the message before it, in the student's code.
fn note<'a>(line: &'a str, file: &str) -> Option<(u32, &'a str)> {
    let (at, text) = line.split_once(": note: ")?;
    let (path, line, _) = place(at);
    Some((if path.ends_with(file) { line } else { 0 }, text))
}

fn parse_line(line: &str, file: &str) -> Option<Raw> {
    for (kind, severity) in [
        (": fatal error: ", Severity::Error),
        (": error: ", Severity::Error),
        (": warning: ", Severity::Warning),
    ] {
        let Some(at) = line.find(kind) else { continue };
        let (path, ln, col) = place(&line[..at]);
        let ours = path.trim_matches('"').ends_with(file);
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
        return Some(Raw {
            severity,
            file: (!ours).then(|| name.to_string()),
            line: ln,
            column: col,
            message: line[at + kind.len()..].trim().to_string(),
            other: 0,
        });
    }
    None
}

/// Linker messages, such as a missing setup() or loop().
fn linker(line: &str) -> Option<Diagnostic> {
    let at = line.find("undefined reference to")?;
    let what = line[at + "undefined reference to".len()..]
        .trim()
        .trim_matches(|c| c == '`' || c == '\'' || c == '‘' || c == '’');
    let message = match what {
        "setup" => {
            "setup() is missing. Every Arduino program needs a setup() and a loop() function."
                .to_string()
        }
        "loop" => "loop() is missing. Every Arduino program needs a setup() and a loop() function."
            .to_string(),
        _ => format!("'{what}' is used but never written (undefined reference)."),
    };
    Some(Diagnostic::error(message))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_layout_mistakes() {
        let d = layout_mistakes("void loop() {\n  for (int i = 0; i < 3; i++);  // three times\n  {\n    blink();\n  }\n  while (!Serial);\n  delay(5);\n  do {\n  } while (a < 3);\n    x();\n}\n");
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!((d[0].line, d[0].column), (2, 30));

        let d = layout_mistakes("  if (a > 5)\n    on();\n    delay(5);\n  else\n    off();\n  for (;;)\n    if (b)\n      x();\n  y();\n");
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!((d[0].line, d[0].column), (3, 5));
        assert!(d[0].message.contains("the if in line 1"));
    }

    #[test]
    fn leaves_out_what_only_follows() {
        let out = "sketch.ino:1:1: error: 'Servo' does not name a type\n\
sketch.ino:3:3: error: 'arm' was not declared in this scope\n\
sketch.ino:4:3: warning: missing terminating \" character\n\
sketch.ino:4:3: error: missing terminating \" character\n";
        let d = parse(
            out,
            "sketch.ino",
            "Servo arm;\nvoid setup() {\n  arm.attach(9);\n",
            &[],
        );
        assert_eq!(d.len(), 2, "{d:?}");
        assert_eq!(d[1].severity, Severity::Error);
    }

    #[test]
    fn reads_gcc_messages() {
        let out = "C:\\Users\\a b\\cache\\sketch.ino: In function 'void loop()':\n\
C:\\Users\\a b\\cache\\sketch.ino:7:3: error: 'ledd' was not declared in this scope; did you mean 'led'?\n\
/tmp/x/sketch.ino:9:1: warning: no return statement in function returning non-void [-Wreturn-type]\n\
/tmp/x/sketch.ino:9:1: warning: a warning without plain words [-Wsomething]\n\
/x/libraries/Servo/src/Servo.cpp:20:2: error: boom\n\
sketch.ino:1:10: fatal error: Foo.h: No such file or directory\n\
/usr/bin/ld: /tmp/cc.ltrans0.ltrans.o: in function `main':\n\
main.cpp:(.text.startup+0x6e): undefined reference to `setup'\n\
collect2: error: ld returned 1 exit status\n";
        let d = parse(out, "sketch.ino", "", &["Servo".into(), "Wire".into()]);
        assert_eq!(d.len(), 5, "{d:?}");
        assert_eq!(
            (d[0].line, d[0].column, d[0].severity),
            (7, 3, Severity::Error)
        );
        assert!(d[0]
            .message
            .starts_with("'ledd' is not known here. Did you mean led?"));
        assert!(d[0]
            .detail
            .as_deref()
            .is_some_and(|t| t.starts_with("'ledd' was not declared")));
        assert_eq!((d[1].line, d[1].severity), (9, Severity::Warning));
        assert_eq!((d[2].line, d[2].message.as_str()), (0, "Servo.cpp: boom"));
        assert!(
            d[3].message.contains("Foo.h was not found") && d[3].message.contains("Servo, Wire")
        );
        assert!(d[4].message.starts_with("setup() is missing"));
    }
}
