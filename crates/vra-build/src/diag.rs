//! Error and warning messages from the compiler, in a form the editor can show.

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
}

/// Reads gcc's output (run with -fdiagnostics-plain-output). Messages for `file`
/// keep their place; messages for other files are kept only when they are errors.
pub fn parse(output: &str, file: &str, libraries: &[String]) -> Vec<Diagnostic> {
    let mut v: Vec<Diagnostic> = Vec::new();
    for raw in output.lines() {
        let line = raw.trim_end();
        if let Some(d) = parse_line(line, file, libraries) {
            if !v.contains(&d) {
                v.push(d);
            }
        } else if let Some(d) = linker(line) {
            if !v.contains(&d) {
                v.push(d);
            }
        }
    }
    v
}

fn parse_line(line: &str, file: &str, libraries: &[String]) -> Option<Diagnostic> {
    // path:line:col: kind: message   (the path may hold a drive letter, "C:\...")
    for (kind, severity) in [
        (": fatal error: ", Severity::Error),
        (": error: ", Severity::Error),
        (": warning: ", Severity::Warning),
    ] {
        let Some(at) = line.find(kind) else { continue };
        let place = &line[..at];
        let message = line[at + kind.len()..].trim().to_string();
        let parts: Vec<&str> = place.rsplitn(3, ':').collect();
        let num = |s: &str| s.parse::<u32>().ok();
        let (path, ln, col) = match parts.as_slice() {
            [c, l, p] if num(c).is_some() && num(l).is_some() => {
                (*p, num(l).unwrap_or(0), num(c).unwrap_or(0))
            }
            [l, ..] if num(l).is_some() => (
                place.rsplit_once(':').map_or(place, |x| x.0),
                num(l).unwrap_or(0),
                0,
            ),
            _ => (place, 0, 0),
        };
        let ours = path.ends_with(file) || path.trim_matches('"').ends_with(file);
        let message = friendly(&message, libraries);
        if ours {
            return Some(Diagnostic {
                severity,
                line: ln,
                column: col,
                message,
            });
        }
        if severity == Severity::Error {
            let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
            return Some(Diagnostic {
                severity,
                line: 0,
                column: 0,
                message: if name.is_empty() {
                    message
                } else {
                    format!("{name}: {message}")
                },
            });
        }
        return None;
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
    Some(Diagnostic {
        severity: Severity::Error,
        line: 0,
        column: 0,
        message,
    })
}

/// Clearer words for a few common messages.
fn friendly(message: &str, libraries: &[String]) -> String {
    if let Some(name) = message.strip_suffix(": No such file or directory") {
        let list = libraries.join(", ");
        return format!(
            "{name} was not found. VSA Simulator has these libraries built in: {list}."
        );
    }
    message.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_gcc_messages() {
        let out = "C:\\Users\\a b\\cache\\sketch.ino: In function 'void loop()':\n\
C:\\Users\\a b\\cache\\sketch.ino:7:3: error: 'ledd' was not declared in this scope; did you mean 'led'?\n\
/tmp/x/sketch.ino:9:1: warning: no return statement\n\
/x/libraries/Servo/src/Servo.cpp:20:2: error: boom\n\
sketch.ino:1:10: fatal error: Foo.h: No such file or directory\n\
/usr/bin/ld: /tmp/cc.ltrans0.ltrans.o: in function `main':\n\
main.cpp:(.text.startup+0x6e): undefined reference to `setup'\n";
        let d = parse(out, "sketch.ino", &["Servo".into(), "Wire".into()]);
        assert_eq!(d.len(), 5, "{d:?}");
        assert_eq!(
            (d[0].line, d[0].column, d[0].severity),
            (7, 3, Severity::Error)
        );
        assert!(d[0].message.starts_with("'ledd' was not declared"));
        assert_eq!((d[1].line, d[1].severity), (9, Severity::Warning));
        assert_eq!((d[2].line, d[2].message.as_str()), (0, "Servo.cpp: boom"));
        assert!(
            d[3].message.contains("Foo.h was not found") && d[3].message.contains("Servo, Wire")
        );
        assert!(d[4].message.starts_with("setup() is missing"));
    }
}
