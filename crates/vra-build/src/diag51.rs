//! Reads the messages of the 8051 C compiler (SDCC) and says them in plain words.

use crate::diag::{end_of_line_above, Diagnostic, Severity};
use crate::plain::{mean, outside, FOREIGN_SIGN, ONE_EQUALS};

/// Names of the ports and registers in reg51.h and reg52.h.
const REGISTERS: [&str; 50] = [
    "P0", "P1", "P2", "P3", "SP", "DPL", "DPH", "PCON", "TCON", "TMOD", "TL0", "TL1", "TH0", "TH1",
    "SCON", "SBUF", "IE", "IP", "PSW", "ACC", "T2CON", "T2MOD", "RCAP2L", "RCAP2H", "TL2", "TH2",
    "TF1", "TR1", "TF0", "TR0", "IE1", "IT1", "IE0", "IT0", "EA", "ES", "ET1", "EX1", "ET0", "EX0",
    "TI", "RI", "RB8", "TB8", "REN", "SM0", "SM1", "TF2", "TR2", "ET2",
];

/// Reads the compiler's output for the program `code` (the same lines as main.c).
pub fn parse(out: &str, code: &str) -> Vec<Diagnostic> {
    let mut v: Vec<Diagnostic> = Vec::new();
    let mut add = |d: Diagnostic| {
        // A word that nothing is known about gives more messages for its line, and
        // one foreign sign gives one for each of its bytes.
        let follows = v.iter().any(|o| {
            o.line != 0
                && o.line == d.line
                && (o.message == d.message
                    || (is(o, "implicit declaration") && is(&d, "parameters"))
                    || (o.message == FOREIGN_SIGN && is(&d, "Undefined identifier")))
        });
        if !follows && !v.contains(&d) {
            v.push(d);
        }
    };
    for l in out.lines() {
        let l = l.trim();
        if let Some(rest) = l.strip_prefix("main.c:") {
            let (num, msg) = rest.split_once(':').unwrap_or((rest, ""));
            let line: u32 = num.trim().parse().unwrap_or(0);
            let mut msg = msg.trim();
            // The preprocessor writes "line:column: error: text".
            let mut column = 0;
            if let Some((c, m)) = msg.split_once(':') {
                if let Ok(c) = c.trim().parse::<u32>() {
                    column = c;
                    msg = m.trim();
                }
            }
            let msg = msg.strip_prefix("fatal ").unwrap_or(msg);
            if let Some(s) = msg.strip_prefix("syntax error:") {
                // "token -> 'P1' ; column 4"
                let token = s.split('\'').nth(1).unwrap_or("");
                let column = s
                    .rsplit("column")
                    .next()
                    .and_then(|c| c.trim().parse().ok())
                    .unwrap_or(1);
                add(syntax_error(token, line, column, msg, code));
            } else if let Some(m) = msg.strip_prefix("error") {
                add(in_plain_words(
                    Severity::Error,
                    line,
                    column,
                    strip_number(m),
                    code,
                ));
            } else if let Some(m) = msg.strip_prefix("warning") {
                let d = in_plain_words(Severity::Warning, line, column, strip_number(m), code);
                // Other warnings are about the compiler's own choices, not the
                // student's code.
                if d.detail.is_some() {
                    add(d);
                }
            }
        } else if let Some(rest) = l.strip_prefix("?ASlink-Warning-Undefined Global ") {
            let name = rest.split_whitespace().next().unwrap_or("");
            let name = name.strip_prefix('_').unwrap_or(name);
            add(match name {
                "main" => no_main(),
                _ => Diagnostic::error(format!(
                    "'{name}' is used, but there is no function or variable with that name."
                )),
            });
        } else if l.starts_with("?ASlink-Error") || l.starts_with("?ASlink-Warning-") {
            let m = l
                .trim_start_matches("?ASlink-Error-")
                .trim_start_matches("?ASlink-Warning-");
            add(in_plain_words(Severity::Error, 0, 0, m.to_string(), code));
        }
    }
    // The compiler goes through the code more than once.
    v.sort_by_key(|d| if d.line == 0 { u32::MAX } else { d.line });
    v
}

/// Whether these words are in the compiler's own message.
fn is(d: &Diagnostic, words: &str) -> bool {
    d.detail.as_deref().is_some_and(|t| t.contains(words))
}

fn no_main() -> Diagnostic {
    Diagnostic::error("main() is missing. Every C program needs a function void main(void).")
}

/// A line of the code without its // comment.
fn line_of(code: &str, line: u32) -> &str {
    code.lines()
        .nth(line.saturating_sub(1) as usize)
        .map_or("", |l| l.split("//").next().unwrap_or(""))
}

/// The line and column of a " that has no partner in its line.
fn open_text(code: &str) -> Option<(u32, u32)> {
    let mut comment = false;
    for (l, n) in code.lines().zip(1..) {
        let mut text = None;
        let c: Vec<char> = l.chars().collect();
        let mut i = 0;
        while i < c.len() {
            let next = c.get(i + 1).copied();
            match (comment, text, c[i]) {
                (true, _, '*') if next == Some('/') => {
                    comment = false;
                    i += 1;
                }
                (true, ..) => {}
                (_, Some(_), '\\') => i += 1,
                (_, Some(_), '"') => text = None,
                (_, Some(_), _) => {}
                (_, None, '"') => text = Some(i as u32 + 1),
                (_, None, '\'') => {
                    // Skip a character such as '"' or '\''.
                    let end = i + if next == Some('\\') { 3 } else { 2 };
                    if c.get(end) == Some(&'\'') {
                        i = end;
                    }
                }
                (_, None, '/') if next == Some('/') => break,
                (_, None, '/') if next == Some('*') => {
                    comment = true;
                    i += 1;
                }
                _ => {}
            }
            i += 1;
        }
        if let Some(at) = text {
            return Some((n, at));
        }
    }
    None
}

/// Ends with the name of one pin of a port, such as P1^0.
fn ends_with_pin(t: &str) -> bool {
    let t: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    let tail = t.as_bytes();
    tail.len() >= 4
        && matches!(tail[tail.len() - 4..], [b'P', p, b'^', b] if p.is_ascii_digit() && b.is_ascii_digit())
}

const NAME_THE_PIN: &str = "A pin needs a name first. Write at the top of the code: sbit LED = P1^0; and then here: LED = 1;";

/// The compiler names only the word where it stopped. Usually a sign is missing
/// before it.
fn syntax_error(token: &str, line: u32, column: u32, msg: &str, code: &str) -> Diagnostic {
    let text = code
        .lines()
        .nth(line.saturating_sub(1) as usize)
        .unwrap_or("");
    // The column is the end of the word: go to its start.
    let start = (column as usize).saturating_sub(token.len());
    let column = if text.get(start..).is_some_and(|t| t.starts_with(token)) {
        start as u32 + 1
    } else {
        column
    };
    let before = text
        .get(..(column as usize).saturating_sub(1))
        .unwrap_or("")
        .trim_end();
    let above = end_of_line_above(code, line);
    let ending = above.and_then(|(l, _)| line_of(code, l).trim_end().chars().last());
    let count = |c: char| code.matches(c).count();
    let brackets = |c: char| line_of(code, line).matches(c).count();
    let at_end = token.is_empty() || token == "end of file";
    let unclosed = open_text(code).filter(|(l, _)| at_end || *l <= line);
    let (line, column, message) = if let Some((l, c)) = unclosed {
        (
            l,
            c,
            "The text is not closed: a \" is missing at its end.".to_string(),
        )
    } else if at_end {
        let missing = if count('{') > count('}') {
            "A closing brace } is missing. Each { needs its own }."
        } else if code.matches("/*").count() > code.matches("*/").count() {
            "A comment is not closed: */ is missing at its end."
        } else {
            "The program ends too early: a sign such as ; or } is missing."
        };
        (line, 0, missing.to_string())
    } else if before.is_empty()
        && ending.is_some_and(|e| !";{}:,(|&+=".contains(e))
        && above.is_some()
    {
        let (l, c) = above.unwrap_or((line, column));
        (
            l,
            c,
            "A semicolon ; is missing at the end of this line.".to_string(),
        )
    } else if token == "}" && count('}') > count('{') {
        (
            line,
            column,
            "There is a closing brace } too many here, or an opening brace { is missing above."
                .to_string(),
        )
    } else if before.ends_with(['0', '1', '2', '3'])
        && before
            .get(..before.len() - 1)
            .is_some_and(|b| b.ends_with('P'))
        && token.starts_with('.')
        || token == "=" && ends_with_pin(before)
    {
        (line, column, NAME_THE_PIN.to_string())
    } else if ["elseif", "elsif", "elif"].iter().any(|w| text.contains(w)) {
        (line, column, "Write else if as two words.".to_string())
    } else if brackets('(') > brackets(')') {
        (
            line,
            column,
            format!("A closing bracket ) is missing before {token}"),
        )
    } else if brackets('(') < brackets(')') {
        (
            line,
            column,
            "There is a closing bracket ) too many in this line, or an opening bracket ( is missing."
                .to_string(),
        )
    } else if count('{') == count('}') && !before.is_empty() && depth(code, line) == 0 {
        (line, column, outside(code))
    } else {
        (
            line,
            column,
            format!("Something is missing or too much before {token}, such as a ; or a bracket."),
        )
    };
    Diagnostic {
        detail: Some(msg.to_string()),
        ..Diagnostic::new(Severity::Error, line, column, message)
    }
}

/// How many braces are open at the start of a line.
fn depth(code: &str, line: u32) -> i32 {
    code.lines()
        .take(line.saturating_sub(1) as usize)
        .flat_map(|l| l.split("//").next().unwrap_or("").chars())
        .map(|c| match c {
            '{' => 1,
            '}' => -1,
            _ => 0,
        })
        .sum()
}

/// A function that is written in the code further down.
fn written_below<'a>(code: &'a str, name: &str, line: u32) -> Option<&'a str> {
    code.lines()
        .skip(line as usize)
        .map(|l| l.split(['{', ';']).next().unwrap_or("").trim())
        .find(|l| {
            l.split_once('(').is_some_and(|(head, _)| {
                let mut words = head.split_whitespace().rev();
                words.next() == Some(name) && words.next().is_some()
            })
        })
}

fn in_plain_words(
    mut severity: Severity,
    line: u32,
    column: u32,
    m: String,
    code: &str,
) -> Diagnostic {
    let name = m.split('\'').nth(1).unwrap_or("");
    let mut column = column;
    if column == 0 && !name.is_empty() {
        column = word_at(code, line, name);
    }
    let plain: String = if m.starts_with("Undefined identifier") {
        if REGISTERS.contains(&name) {
            format!("'{name}' is not known yet. Add this line at the top of the code: #include <reg52.h>")
        } else if let Some(s) = other_letters(code, name) {
            mean(name, s)
        } else {
            format!("'{name}' is not known here. Check its spelling, and make it at the start of the function or at the top of the code.")
        }
    } else if m.starts_with("function")
        && (m.contains("implicit declaration") || m.contains("undeclared"))
    {
        // The program cannot be made without that function.
        severity = Severity::Error;
        if matches!(
            name,
            "pinMode" | "digitalWrite" | "digitalRead" | "analogRead" | "analogWrite"
        ) {
            format!("{name}() is for Arduino boards. For the 8051, name the pin at the top of the code, sbit LED = P1^0; and then write LED = 1;")
        } else if let Some(head) = written_below(code, name, line) {
            format!("{name}() is written further down. Move it above main(), or write this line at the top: {head};")
        } else if let Some(s) = other_letters(code, name) {
            mean(name, s)
        } else {
            format!("There is no function with the name '{name}'. Check its spelling, or write the function above main().")
        }
    } else if m.starts_with("function 'main' undefined") {
        return no_main();
    } else if m.starts_with("too few parameters") {
        "This function needs more values between its brackets.".into()
    } else if m.starts_with("too many parameters") {
        "This function gets too many values between its brackets.".into()
    } else if m.starts_with("Duplicate symbol") || m.contains("already has body") {
        format!("'{name}' is there twice. Keep only one of them, or use another name.")
    } else if m.contains("lvalue required") || m.contains("'lvalue' required") {
        if ends_with_pin(line_of(code, line).split('=').next().unwrap_or("")) {
            NAME_THE_PIN.into()
        } else {
            "Only a variable or a port pin can stand to the left of = . To compare two values, write ==.".into()
        }
    } else if m.contains("must return value") {
        "This function must give a value back: a return line is missing.".into()
    } else if m.contains("overflow in implicit constant conversion") {
        "This number is too large for the variable. An unsigned char holds 0 to 255, an unsigned int 0 to 65535.".into()
    } else if m.starts_with("indirections to different types")
        || m.starts_with("incompatible types")
    {
        "This value does not fit the variable. A text \"…\" needs an array, such as char t[] = \"Hello\"; and one character is written '…'.".into()
    } else if m.starts_with("stray character")
        || m.starts_with("stray '")
        || m.starts_with("extended character")
    {
        let odd = line_of(code, line).chars().position(|c| !c.is_ascii());
        column = odd.map_or(column, |i| i as u32 + 1);
        FOREIGN_SIGN.into()
    } else if m.starts_with("missing terminating") {
        severity = Severity::Error;
        let quote = if m.contains("\"") { '"' } else { '\'' };
        format!("The text is not closed: a {quote} is missing at its end.")
    } else if m.starts_with("Could not get") && m.contains("internal RAM")
        || m.contains("Insufficient") && m.contains("DRAM")
    {
        "The variables do not fit into the small memory of the chip. Make the arrays smaller. An array that never changes can stay with the program: unsigned char code t[] = {1, 2, 3};".into()
    } else if let Some(file) = m.strip_suffix(": No such file or directory") {
        format!("{file} was not found. For the 8051, use #include <reg51.h> or #include <reg52.h>.")
    } else {
        return Diagnostic::new(severity, line, column, m);
    };
    Diagnostic {
        detail: Some(m),
        ..Diagnostic::new(severity, line, column, plain)
    }
}

/// The words of a piece of code.
fn words(code: &str) -> impl Iterator<Item = &str> {
    code.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
}

/// The same name with other capital letters: from the code, or a register.
fn other_letters<'a>(code: &'a str, name: &str) -> Option<&'a str> {
    let same = |w: &&str| w.eq_ignore_ascii_case(name) && *w != name;
    words(code)
        .find(same)
        .or_else(|| REGISTERS.into_iter().find(same))
}

/// The column of a word in its line, or 0.
fn word_at(code: &str, line: u32, name: &str) -> u32 {
    let text = line_of(code, line);
    let part = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
    text.match_indices(name)
        .find(|(i, _)| {
            !part(text[..*i].chars().next_back()) && !part(text[i + name.len()..].chars().next())
        })
        .map_or(0, |(i, _)| text[..i].chars().count() as u32 + 1)
}

/// Removes the message number: " 112: function ..." -> "function ...".
fn strip_number(m: &str) -> String {
    let m = m.trim_start();
    let rest = m.trim_start_matches(|c: char| c.is_ascii_digit());
    rest.trim_start_matches(':').trim().to_string()
}

/// Warns about = where == was meant: the compiler says nothing about it.
pub fn one_equals(d: &mut Vec<Diagnostic>, code: &str) {
    for (l, n) in code.lines().zip(1..) {
        let t = l.split("//").next().unwrap_or("");
        let Some((i, w)) = ["if", "while"]
            .iter()
            .filter_map(|w| t.find(w).map(|i| (i, w)))
            .min()
        else {
            continue;
        };
        let head = t[..i].trim_start_matches([' ', '\t', '}']).trim();
        let rest = t[i + w.len()..].trim_start();
        if !(head.is_empty() || head == "else") || !rest.starts_with('(') {
            continue;
        }
        let inside = rest[1..].trim_start();
        let name = inside
            .find(|c: char| !(c.is_ascii_alphanumeric() || "_[]^.".contains(c)))
            .unwrap_or(0);
        let after = inside[name..].trim_start();
        if name > 0 && after.starts_with('=') && !after.starts_with("==") {
            let column = t.len() - after.len();
            d.push(Diagnostic::new(
                Severity::Warning,
                n,
                column as u32 + 1,
                ONE_EQUALS,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_messages() {
        let code =
            "#include <reg5.h>\nvoid main(void) {\n  int a = 1 // one\n  P1 = a;\n  f();\n}\n";
        let d = parse("main.c:4: syntax error: token -> 'P1' ; column 4\nmain.c:5: warning 112: function 'f' implicit declaration\n?ASlink-Warning-Undefined Global _f referenced by module main\nmain.c:1:10: fatal error: reg5.h: No such file or directory\nmain.c:5: warning 126: unreachable code\n", code);
        assert_eq!(d.len(), 4, "{d:?}");
        // The semicolon is missing at the end of the line above.
        assert_eq!((d[1].line, d[1].column), (3, 12));
        assert!(d[1].message.starts_with("A semicolon ; is missing"));
        assert_eq!((d[2].severity, d[2].column), (Severity::Error, 3));
        assert!(d[2].message.contains("no function with the name 'f'"));
        assert!(d[3].message.contains("'f'"));
        assert_eq!((d[0].line, d[0].column), (1, 10));
        assert!(d[0].message.starts_with("reg5.h was not found"));

        let d = parse(
            "main.c:2: syntax error: token -> 'P1' ; column 9\n",
            "void main(void) {\n  a = b P1;\n}\n",
        );
        assert_eq!((d[0].line, d[0].column), (2, 9));
        assert!(d[0].message.contains("before P1"));
    }

    /// The first message for one line of code inside main().
    fn first(out: &str, line: &str) -> Diagnostic {
        parse(out, &format!("void main(void) {{\n{line}\n}}\n"))[0].clone()
    }

    #[test]
    fn typical_mistakes() {
        let d = first(
            "main.c:2: syntax error: token -> '=' ; column 8\n",
            "  P1^0 = 1;",
        );
        assert_eq!(d.message, NAME_THE_PIN);
        let d = first(
            "main.c:2: syntax error: token -> '.0' ; column 6\n",
            "  P1.0 = 1;",
        );
        assert_eq!(d.message, NAME_THE_PIN);
        let d = first(
            "main.c:2: syntax error: token -> '{' ; column 15\n",
            "  if (P1 == 3 {",
        );
        assert!(
            d.message
                .starts_with("A closing bracket ) is missing before {"),
            "{d:?}"
        );
        let d = first(
            "main.c:5: syntax error: token -> '' ; column 1\n",
            "  printf(\"Hello);",
        );
        assert_eq!((d.line, d.column), (2, 10));
        assert!(d.message.starts_with("The text is not closed"));
        let d = first(
            "main.c:2: error 20: Undefined identifier 'led'\n",
            "  led = 0;",
        );
        assert!(d.message.starts_with("'led' is not known here"));
        let d = parse(
            "main.c:3: error 20: Undefined identifier 'led'\n",
            "sbit LED = P1^0;\nvoid main(void) {\n  led = 0;\n}\n",
        );
        assert!(d[0].message.contains("Write it as LED"));
        assert_eq!((d[0].line, d[0].column), (3, 3));
        let d = first(
            "main.c:2: error 20: Undefined identifier 'TMOD'\n",
            "  TMOD = 1;",
        );
        assert!(d.message.contains("#include <reg52.h>"));
        let d = parse(
            "main.c:2: warning 112: function 'wait' implicit declaration\nmain.c:2: error 101: too many parameters\n",
            "void main(void) {\n  wait(5);\n}\nvoid wait(int t) {\n}\n",
        );
        assert_eq!(d.len(), 1);
        assert!(d[0].message.ends_with("at the top: void wait(int t);"));
        let d = first("main.c:2: error 253: function 'main' undefined\n", "");
        assert!(d.message.starts_with("main() is missing") && d.line == 0);
    }

    #[test]
    fn finds_one_equals() {
        let mut d = Vec::new();
        one_equals(
            &mut d,
            "if (a == 3) x();\n  } else if (a = 3) {\nwhile (P1^0 = 1);\nif (b != 3) c = 4;\nwhile (n <= 3) n++;\nif (a + b == 2) i = 1;\n",
        );
        assert_eq!(
            d.iter().map(|d| (d.line, d.column)).collect::<Vec<_>>(),
            [(2, 16), (3, 13)]
        );
    }
}
