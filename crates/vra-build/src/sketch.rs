//! Turns an Arduino sketch into C++, as the Arduino IDE does: it adds
//! `#include <Arduino.h>` and a prototype of every function, so that a function
//! can be used before the line where it is written. `#line` directives keep the
//! line numbers of error messages the same as in the editor.

/// The sketch as C++ source. `file` is the name used in error messages.
pub fn to_cpp(code: &str, file: &str) -> String {
    let clean = blank(code);
    let found = functions(&clean);
    let mut out = String::with_capacity(code.len() + 256);
    out.push_str("#include <Arduino.h>\n");
    out.push_str(&format!("#line 1 \"{file}\"\n"));
    let protos: Vec<&Function> = found
        .defined
        .iter()
        .filter(|f| !found.declared.contains(&f.name))
        .collect();
    let Some(first) = protos.first().map(|_| found.defined[0].line) else {
        out.push_str(code);
        if !code.ends_with('\n') {
            out.push('\n');
        }
        return out;
    };
    for (i, line) in code.split_inclusive('\n').enumerate() {
        if i + 1 == first {
            for f in &protos {
                out.push_str(&f.prototype);
                out.push('\n');
            }
            out.push_str(&format!("#line {first} \"{file}\"\n"));
        }
        out.push_str(line);
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// The `#include` names in a source file (comments ignored).
pub fn includes(code: &str) -> Vec<String> {
    let clean = blank_comments(code);
    let mut v = Vec::new();
    for line in clean.lines() {
        let t = line.trim_start();
        let Some(rest) = t.strip_prefix('#') else {
            continue;
        };
        let rest = rest.trim_start();
        let Some(rest) = rest.strip_prefix("include") else {
            continue;
        };
        let rest = rest.trim_start();
        let close = match rest.chars().next() {
            Some('<') => '>',
            Some('"') => '"',
            _ => continue,
        };
        if let Some(end) = rest[1..].find(close) {
            let name = rest[1..1 + end].trim().to_string();
            if !name.is_empty() && !v.contains(&name) {
                v.push(name);
            }
        }
    }
    v
}

#[derive(Debug)]
struct Function {
    name: String,
    prototype: String,
    /// Line (from 1) where the definition starts.
    line: usize,
}

struct Found {
    defined: Vec<Function>,
    declared: Vec<String>,
}

/// Blanks comments only (keeps strings, for #include "x.h").
fn blank_comments(code: &str) -> String {
    let mut out = String::with_capacity(code.len());
    let b: Vec<char> = code.chars().collect();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == '/' && b.get(i + 1) == Some(&'/') {
            while i < b.len() && b[i] != '\n' {
                out.push(' ');
                i += 1;
            }
            continue;
        }
        if c == '/' && b.get(i + 1) == Some(&'*') {
            out.push_str("  ");
            i += 2;
            while i < b.len() && !(b[i] == '*' && b.get(i + 1) == Some(&'/')) {
                out.push(if b[i] == '\n' { '\n' } else { ' ' });
                i += 1;
            }
            if i < b.len() {
                out.push_str("  ");
                i += 2;
            }
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// The code with comments, strings and character literals replaced by spaces
/// (line breaks kept), so that braces and semicolons in them are not counted.
fn blank(code: &str) -> String {
    let b: Vec<char> = blank_comments(code).chars().collect();
    let mut out = String::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == '"' || c == '\'' {
            out.push(c);
            i += 1;
            while i < b.len() && b[i] != c && b[i] != '\n' {
                if b[i] == '\\' && i + 1 < b.len() {
                    out.push(' ');
                    i += 1;
                }
                out.push(' ');
                i += 1;
            }
            if i < b.len() {
                out.push(b[i]);
                i += 1;
            }
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Functions defined and declared at the top level of the cleaned code.
fn functions(clean: &str) -> Found {
    let b: Vec<char> = clean.chars().collect();
    let mut defined = Vec::new();
    let mut declared = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    let mut line_start = true;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if line_start && c == '#' {
            // A preprocessor line (with its continuation lines).
            while i < b.len() && b[i] != '\n' {
                if b[i] == '\\' && b.get(i + 1) == Some(&'\n') {
                    i += 1;
                }
                i += 1;
            }
            if depth == 0 {
                start = i;
            }
            continue;
        }
        if c == '\n' {
            line_start = true;
        } else if !c.is_whitespace() {
            line_start = false;
        }
        match c {
            '{' => {
                if depth == 0 {
                    let head: String = b[start..i].iter().collect();
                    if let Some((name, proto)) = header(&head) {
                        let skip = head.len() - head.trim_start().len();
                        let at = start + head.chars().take(skip).count();
                        let line = 1 + b[..at].iter().filter(|&&c| c == '\n').count();
                        defined.push(Function {
                            name,
                            prototype: proto,
                            line,
                        });
                    }
                }
                depth += 1;
            }
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    start = i + 1;
                }
            }
            ';' if depth == 0 => {
                let stmt: String = b[start..i].iter().collect();
                if let Some((name, _)) = header(&stmt) {
                    declared.push(name);
                }
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    Found { defined, declared }
}

/// If `head` is the head of a function definition such as `int add(int a, int b = 2)`,
/// returns the function's name and its prototype (`int add(int a, int b);`).
fn header(head: &str) -> Option<(String, String)> {
    let h = head.split_whitespace().collect::<Vec<_>>().join(" ");
    let h = h.trim();
    if !h.ends_with(')') {
        return None;
    }
    if has_top_eq(h) || h.contains("operator") || h.contains("template") {
        return None;
    }
    let first = h.split([' ', '(']).next().unwrap_or("");
    if [
        "typedef",
        "namespace",
        "class",
        "struct",
        "union",
        "enum",
        "extern",
        "using",
    ]
    .contains(&first)
    {
        return None;
    }
    // The '(' that matches the last ')'.
    let chars: Vec<char> = h.chars().collect();
    let mut d = 0i32;
    let mut open = None;
    for k in (0..chars.len()).rev() {
        match chars[k] {
            ')' => d += 1,
            '(' => {
                d -= 1;
                if d == 0 {
                    open = Some(k);
                    break;
                }
            }
            _ => {}
        }
    }
    let open = open?;
    let before: String = chars[..open].iter().collect();
    let before = before.trim_end();
    let name_start = before
        .char_indices()
        .rev()
        .take_while(|(_, c)| c.is_alphanumeric() || *c == '_')
        .last()
        .map(|(k, _)| k)?;
    let name = &before[name_start..];
    if name.is_empty() || name.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        return None;
    }
    if [
        "if", "while", "for", "switch", "return", "sizeof", "catch", "else", "do",
    ]
    .contains(&name)
    {
        return None;
    }
    let ret = before[..name_start].trim_end();
    // No return type (a macro such as ISR(...), or a constructor), or a member function.
    if ret.is_empty() || ret.ends_with("::") || ret.ends_with(',') || ret.ends_with('(') {
        return None;
    }
    let last_word = ret
        .split([' ', '*', '&'])
        .rfind(|w| !w.is_empty())
        .unwrap_or("");
    if ["return", "else", "new", "delete", "case", "goto"].contains(&last_word) {
        return None;
    }
    let params: String = chars[open + 1..chars.len() - 1].iter().collect();
    let proto = format!("{ret} {name}({});", strip_defaults(&params));
    Some((name.to_string(), proto))
}

/// True if `s` has an '=' outside brackets (an initialiser, not a function).
fn has_top_eq(s: &str) -> bool {
    let mut d = 0i32;
    for c in s.chars() {
        match c {
            '(' | '[' | '<' => d += 1,
            ')' | ']' | '>' => d -= 1,
            '=' if d == 0 => return true,
            _ => {}
        }
    }
    false
}

/// Removes default values from a parameter list: `int a, int b = 2` -> `int a, int b`.
fn strip_defaults(params: &str) -> String {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut d = 0i32;
    for c in params.chars() {
        match c {
            '(' | '[' | '<' | '{' => d += 1,
            ')' | ']' | '>' | '}' => d -= 1,
            _ => {}
        }
        if c == ',' && d == 0 {
            parts.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    parts.push(cur);
    parts
        .iter()
        .map(|p| {
            let mut d = 0i32;
            let mut end = p.len();
            for (k, c) in p.char_indices() {
                match c {
                    '(' | '[' | '<' | '{' => d += 1,
                    ')' | ']' | '>' | '}' => d -= 1,
                    '=' if d == 0 => {
                        end = k;
                        break;
                    }
                    _ => {}
                }
            }
            p[..end].trim().to_string()
        })
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_prototypes_before_the_first_function() {
        let code = "int led = 13;\n\nvoid setup() {\n  blink(3);\n}\n\nvoid loop() {}\n\nvoid blink(int n, int ms = 100) {\n  if (n) { delay(ms); }\n}\n";
        let cpp = to_cpp(code, "sketch.ino");
        assert!(cpp.starts_with("#include <Arduino.h>\n#line 1 \"sketch.ino\"\nint led = 13;\n\n"));
        assert!(cpp.contains("void setup();\nvoid loop();\nvoid blink(int n, int ms);\n#line 3 \"sketch.ino\"\nvoid setup() {"));
    }

    #[test]
    fn skips_declared_functions_macros_and_strings() {
        let code = "void f();\n// void nope() {\nconst char *s = \"x() {\";\nISR(TIMER1_COMPA_vect) {\n}\nstruct P { int a; };\nint arr[] = {1, 2};\nvoid f() {}\nstatic unsigned long g(char c)\n{\n  return c;\n}\n";
        let cpp = to_cpp(code, "s.ino");
        assert!(!cpp.contains("void f();\nstatic"), "{cpp}");
        assert!(
            cpp.contains("static unsigned long g(char c);\n#line 8 \"s.ino\"\n"),
            "{cpp}"
        );
        assert!(!cpp.contains("nope();"));
        assert!(!cpp.contains("ISR(TIMER1_COMPA_vect);"));
    }

    #[test]
    fn no_functions_no_prototypes() {
        assert_eq!(
            to_cpp("int x;", "a.ino"),
            "#include <Arduino.h>\n#line 1 \"a.ino\"\nint x;\n"
        );
    }

    #[test]
    fn finds_includes() {
        let code = "#include <Wire.h>\n  # include \"My.h\"\n// #include <No.h>\n/* #include <No2.h> */\n#include<Servo.h>\n";
        assert_eq!(includes(code), vec!["Wire.h", "My.h", "Servo.h"]);
    }
}
