//! The compiler's messages in plain words. Beginners read "A semicolon ; is
//! missing at the end of this line" instead of "expected ';' before '}' token";
//! the compiler's own words are shown below, since teachers and web pages use them.

use crate::diag::end_of_line_above;

/// What stands at the place of a message, to explain it well.
#[derive(Debug, Clone, Copy, Default)]
pub struct Site<'a> {
    /// The whole program.
    pub code: &'a str,
    /// The line the message points at, from 1 (0 if there is none).
    pub line: u32,
    /// The column in that line, from 1 (0 if there is none).
    pub column: u32,
    /// The line of a note that belongs to the message ("to match this '{'").
    pub other: u32,
}

impl<'a> Site<'a> {
    fn text(&self) -> &'a str {
        match self.line {
            0 => "",
            n => self.code.lines().nth(n as usize - 1).unwrap_or(""),
        }
    }

    /// The line from the place of the message on, without a comment at its end.
    fn rest(&self) -> &'a str {
        let from = (self.column as usize).saturating_sub(1);
        let rest = self.text().get(from..).unwrap_or("");
        rest.split("//").next().unwrap_or("").trim()
    }

    /// The last line with code above it.
    fn above(&self) -> &'a str {
        end_of_line_above(self.code, self.line)
            .and_then(|(n, _)| self.code.lines().nth(n as usize - 1))
            .map_or("", |l| l.split("//").next().unwrap_or("").trim())
    }

    /// The word at the place of the message is followed by this sign.
    fn followed_by(&self, sign: char) -> bool {
        self.rest()
            .trim_start_matches(|c: char| c.is_alphanumeric() || c == '_')
            .trim_start()
            .starts_with(sign)
    }

    /// The place of the message is the first thing in its line.
    fn starts_line(&self) -> bool {
        let to = (self.column as usize).saturating_sub(1);
        self.text().get(..to).is_some_and(|t| t.trim().is_empty())
    }
}

/// Classes and objects that come from a library, with the file to include.
const LIBRARIES: [(&str, &str); 14] = [
    ("Servo", "Servo.h"),
    ("LiquidCrystal", "LiquidCrystal.h"),
    ("LiquidCrystal_I2C", "LiquidCrystal_I2C.h"),
    ("DHT", "DHT.h"),
    ("DHT11", "DHT.h"),
    ("DHT22", "DHT.h"),
    ("Wire", "Wire.h"),
    ("SPI", "SPI.h"),
    ("EEPROM", "EEPROM.h"),
    ("SoftwareSerial", "SoftwareSerial.h"),
    ("Adafruit_SSD1306", "Adafruit_SSD1306.h"),
    ("SSD1306_WHITE", "Adafruit_SSD1306.h"),
    ("WiFi", "WiFi.h"),
    ("_delay_ms", "util/delay.h"),
];

const TYPES: [&str; 16] = [
    "int", "float", "double", "char", "long", "short", "bool", "boolean", "byte", "unsigned",
    "signed", "const", "String", "void", "static", "word",
];

fn include_for(name: &str) -> Option<String> {
    LIBRARIES.iter().find(|(n, _)| *n == name).map(|(_, file)| {
        format!(
            "'{name}' is not known yet. Add this line at the top of the code: #include <{file}>"
        )
    })
}

/// The texts in single quotes, in order.
fn quoted(m: &str) -> Vec<&str> {
    m.split('\'').skip(1).step_by(2).collect()
}

/// "void Servo::attach(int, int)" gives ("attach", 2).
fn signature(s: &str) -> Option<(&str, usize)> {
    let open = s.find('(')?;
    let name = s[..open]
        .rsplit(|c: char| !(c.is_alphanumeric() || c == '_'))
        .next()?;
    let list = s[open + 1..s.rfind(')')?].trim();
    let count = match list {
        "" | "void" => 0,
        _ => list.split(',').count(),
    };
    Some((name, count))
}

/// The name of a thing without its type: "void setup()" gives "setup()", "int x" gives "x".
fn bare(s: &str) -> String {
    match signature(s) {
        Some((name, _)) if !name.is_empty() => format!("{name}()"),
        _ => s.rsplit([' ', '*', '&']).next().unwrap_or(s).to_string(),
    }
}

/// "Did you mean", or a word about capital letters if that is the only difference.
pub fn mean(name: &str, better: &str) -> String {
    if better.eq_ignore_ascii_case(name) {
        format!(
            "'{name}' is not known. Write it as {better}: capital and small letters are different."
        )
    } else {
        format!("'{name}' is not known here. Did you mean {better}?")
    }
}

/// How a missing sign is called.
fn sign(s: &str) -> Option<&'static str> {
    Some(match s {
        ";" => "A semicolon ;",
        ")" => "A closing bracket )",
        "(" => "An opening bracket (",
        "]" => "A closing square bracket ]",
        "[" => "An opening square bracket [",
        "}" => "A closing brace }",
        "{" => "An opening brace {",
        "," => "A comma ,",
        ":" => "A colon :",
        "=" => "An equals sign =",
        "<" => "The sign <",
        ">" => "The sign >",
        "while" => "The word while",
        _ => return None,
    })
}

/// The thing after "before" in "expected ';' before 'x'", as it is written in the code.
fn before(m: &str) -> Option<String> {
    let t = m.split(" before ").nth(1)?;
    if let Some(q) = quoted(t).first() {
        return Some((*q).to_string());
    }
    Some(match t {
        "numeric constant" => "the number".into(),
        "string constant" => "the text in quotes".into(),
        "end of line" | "end of input" => "the end".into(),
        t => t.trim_end_matches(" token").to_string(),
    })
}

/// True if the name gets its type somewhere in the code, so it exists, but not here.
fn declared_elsewhere(code: &str, name: &str) -> bool {
    code.lines().any(|l| {
        let words: Vec<&str> = l
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .filter(|w| !w.is_empty())
            .collect();
        words
            .windows(2)
            .any(|w| w[1] == name && (TYPES.contains(&w[0]) || w[0].ends_with("_t")))
    })
}

/// Also used for the 8051.
pub const ONE_EQUALS: &str =
    "A single = puts a value into the variable. To compare two values, write ==.";
pub const FOREIGN_SIGN: &str = "This sign cannot be used in code. It often comes with text copied from a web page: delete it and type it on the keyboard.";

/// For instructions that are written between the functions.
pub fn outside(code: &str) -> String {
    let place = if code.contains("main") {
        "main()"
    } else {
        "setup() or loop()"
    };
    format!("This line stands outside of the functions. Put it between the {{ and }} of {place}.")
}

/// The message in plain words, or None if there are none for it.
pub fn explain(message: &str, at: &Site) -> Option<String> {
    let text = message.replace(['‘', '’', '`'], "'");
    // Without the name of the compiler option at the end.
    let m = text.split(" [-").next().unwrap_or(&text).trim();
    let q = quoted(m);
    let (first, second) = (q.first().copied().unwrap_or(""), q.get(1).copied());
    let has = |s: &str| m.contains(s);
    let starts = |s: &str| m.starts_with(s);

    if let Some(t) = missing_or_extra(m, at) {
        return Some(t);
    }
    if let Some(t) = names(m, first, second, at) {
        return Some(t);
    }
    if let Some(t) = calls_and_values(m, first, second) {
        return Some(t);
    }
    let fixed = if starts("suggest parentheses around assignment used as truth value") {
        ONE_EQUALS
    } else if starts("suggest braces around empty body") {
        "The ; right after the brackets ends this instruction, so the lines below it always run. Remove this ;"
    } else if starts("statement has no effect") || starts("value computed is not used") {
        "This line does nothing. Are the brackets ( ) of a function missing, or was = meant instead of == ?"
    } else if starts("comparisons like") {
        "Compare in two steps, for example: if (x > 10 && x < 20)"
    } else if starts("division by zero") {
        "A number cannot be divided by 0."
    } else if starts("no return statement in function returning non-void")
        || starts("control reaches end of non-void function")
    {
        "This function must give a value back: a return line is missing."
    } else if starts("lvalue required") {
        "Only a variable can stand to the left of = . To compare two values, write ==."
    } else if starts("missing terminating \"") {
        "The text is not closed: a \" is missing at its end."
    } else if starts("missing terminating '") {
        "Text goes between \" and \". Only a single letter goes between ' and '."
    } else if starts("missing terminating >") || starts("#include expects") {
        "Write the name of the library like this: #include <Servo.h>"
    } else if starts("extended character") || starts("stray '") {
        FOREIGN_SIGN
    } else if has("without a previous 'if'") {
        "This else has no if before it. Often there is a ; right after the if ( ), or a brace is missing."
    } else if starts("break statement not within") {
        "break can only be used inside a loop or a switch."
    } else if starts("continue statement not within") {
        "continue can only be used inside a loop."
    } else if starts("case label") || starts("'case' label") {
        "case can only be used inside the { } of a switch."
    } else if starts("duplicate case value") || starts("duplicate case label") {
        "This case is there twice. Each case needs its own value."
    } else if starts("jump to case label") {
        "A case above makes a new variable. Put { and } around the lines of that case."
    } else if starts("return-statement with a value") || starts("'return' with a value") {
        "This function is void, so it gives no value back. Remove the value after return, or write a type such as int in place of void."
    } else if starts("return-statement with no value") || starts("'return' with no value") {
        "This function must give a value back. Write the value after return."
    } else if starts("void value not ignored") || starts("invalid use of void expression") {
        "This function gives no value back (it is void), so its result cannot be used."
    } else if starts("invalid suffix") {
        "A sign is missing after the number, or a name starts with a digit. Names must start with a letter."
    } else if starts("statement cannot resolve address of overloaded function")
        || has("did you forget the '()'")
    {
        "The brackets ( ) are missing after the name of the function."
    } else {
        ""
    };
    (!fixed.is_empty()).then(|| fixed.to_string())
}

/// Signs that are missing or too many: ; ( ) { } and so on.
fn missing_or_extra(m: &str, at: &Site) -> Option<String> {
    let has = |s: &str| m.contains(s);
    if has("expected '}' at end of input")
        || has("expected declaration or statement at end of input")
    {
        return Some(match at.other {
            0 => "A closing brace } is missing. Each { needs its own }.".into(),
            n => format!("A closing brace }} is missing: the {{ in line {n} is never closed."),
        });
    }
    if m.starts_with("a function-definition is not allowed here") {
        return Some("A function cannot start inside another function. A closing brace } is missing above this line.".into());
    }
    if has("before '}' token")
        && (m.starts_with("expected declaration")
            || m.starts_with("expected identifier or '('")
            || m.starts_with("expected unqualified-id"))
    {
        return Some(
            "There is a closing brace } too many here, or an opening brace { is missing above."
                .into(),
        );
    }
    let next = before(m)?;
    let what = m.split(" before ").next()?.strip_prefix("expected ")?;
    if what == "initializer" || what.starts_with("',' or ';'") || what.starts_with("'=', ',', ';'")
    {
        return Some(if at.starts_line() {
            "A semicolon ; is missing at the end of the line above.".into()
        } else if at.rest().is_empty() {
            "A semicolon ; is missing at the end of this line.".into()
        } else {
            format!("Something is missing before {next}, such as = or ;")
        });
    }
    if matches!(
        what,
        "unqualified-id"
            | "identifier"
            | "identifier or '('"
            | "constructor, destructor, or type conversion"
            | "declaration specifiers or '...'"
    ) {
        return Some(match next.as_str() {
            "{" if at.above().ends_with(';') => "There is a ; too many at the end of the line above: the { of the function follows it.".into(),
            "{" => "No function belongs to this {".into(),
            "the number" => "A name is needed here, not a number. Names start with a letter. If the name was made with #define, use another name.".into(),
            _ if what == "declaration specifiers or '...'" => "In the brackets of a new function, each name needs its type, such as int pin.".into(),
            _ => outside(at.code),
        });
    }
    if matches!(what, "primary-expression" | "expression") {
        return Some(if TYPES.contains(&next.as_str()) {
            format!("Leave out the word {next} here. The type is written only where the variable is made.")
        } else if matches!(next.as_str(), ")" | "," | ";" | "]" | "}") {
            format!("A value is missing before the {next}")
        } else {
            format!("Something is missing or too much before {next}")
        });
    }
    let wanted = quoted(what).first().copied()?;
    let missing = sign(wanted)?;
    let line = at.text().split("//").next().unwrap_or("");
    if wanted == ";" && line.trim_start().starts_with("for") {
        return Some("The three parts of for ( ) need a ; between them, for example: for (int i = 0; i < 10; i++)".into());
    }
    if wanted == ")" && line.matches('(').count() == line.matches(')').count() {
        return Some(format!(
            "Something is missing before {next}, such as a comma , or a sign like +"
        ));
    }
    Some(if at.rest().is_empty() {
        format!("{missing} is missing at the end of this line.")
    } else {
        format!("{missing} is missing before {next}")
    })
}

/// Names that are not known, or are used twice.
fn names(m: &str, first: &str, second: Option<&str>, at: &Site) -> Option<String> {
    let suggestion = m.contains("did you mean").then_some(second).flatten();
    let unknown = m.contains("was not declared in this scope")
        || m.contains("undeclared (first use")
        || m.starts_with("implicit declaration of function");
    if unknown {
        return Some(if let Some(t) = include_for(first) {
            t
        } else if let Some(s) =
            suggestion.filter(|s| first.len() > 2 || s.eq_ignore_ascii_case(first))
        {
            mean(first, s)
        } else if at.followed_by('(') {
            format!("There is no function with the name '{first}'. Check its spelling.")
        } else if declared_elsewhere(at.code, first) {
            format!("'{first}' is made inside another function, or further down. Move its line to the top of the code, above setup().")
        } else {
            format!("'{first}' is not known here. Check its spelling, or make it first, for example: int {first};")
        });
    }
    if m.contains("does not name a type") || m.starts_with("unknown type name") {
        return Some(if let Some(t) = include_for(first) {
            t
        } else if matches!(first, "include" | "define") {
            format!("The sign # is missing before {first}.")
        } else if matches!(first, "from" | "import" | "def") {
            "This looks like Python code. This board needs a program in C or C++.".into()
        } else if at.followed_by('(') || at.followed_by('=') || at.followed_by('.') {
            outside(at.code)
        } else if let Some(s) = suggestion {
            mean(first, s)
        } else {
            format!("'{first}' is not a type. Check its spelling: int, float, bool, char, String…")
        });
    }
    if m.contains("has no member named") {
        let member = second.unwrap_or("");
        // The object is named in the code, not in the message.
        let object = at
            .text()
            .split(&format!(".{member}"))
            .next()
            .filter(|t| t.len() < at.text().len())
            .and_then(|t| {
                t.rsplit(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .next()
            })
            .filter(|t| !t.is_empty())
            .unwrap_or("This object");
        return Some(match quoted(m).get(2) {
            Some(s) if m.contains("did you mean") => {
                format!("{object} has no '{member}'. Did you mean {s}?")
            }
            _ => format!("{object} has no '{member}'. Check its spelling."),
        });
    }
    if m.starts_with("redefinition of")
        || m.starts_with("redeclaration of")
        || m.starts_with("conflicting declaration")
        || m.contains("redeclared as different kind of")
    {
        let name = bare(first);
        return Some(match at.other {
            // The first one is in the files of the board.
            0 => format!("The board's own files already use the name {name}. Choose another name for yours, for example my_{name}."),
            n => format!("{name} is there twice: the first one is in line {n}. Keep only one of them, or use another name."),
        });
    }
    if let Some(t) = m.strip_prefix("invalid preprocessing directive ") {
        let mut words = t.split("; did you mean ");
        let name = words.next().unwrap_or("");
        return Some(match words.next() {
            Some(better) => mean(name, better.trim_end_matches('?')),
            None => format!("'{name}' is not known. Did you mean #include or #define?"),
        });
    }
    if m.starts_with("ambiguating new declaration of") {
        return Some(format!(
            "The type before {} is missing or different. Write void setup() and void loop().",
            bare(first)
        ));
    }
    if m.starts_with("ISO C++ forbids declaration of")
        || m.starts_with("type defaults to 'int' in declaration of")
        || m.starts_with("return type defaults to")
    {
        let name = if m.starts_with("ISO") {
            first
        } else {
            second.unwrap_or("the name")
        };
        return Some(format!(
            "The type is missing before {name}, such as int or void."
        ));
    }
    None
}

/// Values that do not fit, and functions that get the wrong values.
fn calls_and_values(m: &str, first: &str, second: Option<&str>) -> Option<String> {
    if m.starts_with("too few arguments to function")
        || m.starts_with("too many arguments to function")
    {
        let (name, count) = signature(first).unwrap_or((first, 0));
        let few = m.starts_with("too few");
        return Some(match count {
            _ if !first.contains('(') => {
                format!("{first}() gets the wrong number of values between its brackets.")
            }
            0 => format!("{name}() takes no value: nothing stands between its brackets."),
            1 if few => format!("{name}() needs a value between its brackets."),
            1 => format!("{name}() takes only 1 value between its brackets."),
            n if few => format!(
                "{name}() needs {n} values between its brackets, with a comma between them."
            ),
            n => format!("{name}() takes only {n} values between its brackets."),
        });
    }
    if m.starts_with("no matching function for call to") {
        let (name, _) = signature(first).unwrap_or((first, 0));
        return Some(format!("{name}() cannot be used with these values. Check how many there are between the brackets, and their order."));
    }
    if m.contains("cannot be used as a function") {
        return Some(format!("{} is a variable, not a function, so no brackets ( ) can follow it. Use another name for one of them.", bare(first)));
    }
    if m.starts_with("assignment of read-only")
        || m.starts_with("increment of read-only")
        || m.starts_with("decrement of read-only")
    {
        return Some(format!(
            "{first} is a constant (const), so its value cannot change."
        ));
    }
    if m.starts_with("invalid conversion from")
        || m.starts_with("cannot convert")
        || m.contains("makes integer from pointer without a cast")
    {
        if first.contains("(*)") {
            return Some("The brackets ( ) are missing after the name of the function.".into());
        }
        let to = second.unwrap_or("");
        let text = first.contains("char*") || first.contains("char *") || first.contains("String");
        let number = matches!(
            to,
            "int"
                | "char"
                | "uint8_t"
                | "uint16_t"
                | "unsigned int"
                | "long int"
                | "long unsigned int"
                | "unsigned char"
                | "float"
                | "double"
                | "byte"
                | "bool"
        ) || to.starts_with("uint");
        return Some(if text && number {
            "This is text, but a number is needed here. Numbers are written without quotes.".into()
        } else if to.contains('*') || to.contains('&') {
            "This value cannot be used here. Check the kind of value that is needed.".into()
        } else {
            format!("A value of the type {first} cannot be used where {to} is needed.")
        });
    }
    if m.starts_with("invalid operands of types") {
        return Some("These two values cannot be put together like this. To join text and values, start with String, for example: String(\"T = \") + t".into());
    }
    if m.starts_with("invalid types") && m.contains("array subscript") {
        return Some("The square brackets [ ] can only follow an array.".into());
    }
    if m.starts_with("request for member") {
        return Some(format!(
            "{} has no functions of its own, so no dot . can follow it.",
            second.unwrap_or("This variable")
        ));
    }
    if m.contains("changes value from") {
        let q = quoted(m);
        if let [_, to, from, becomes, ..] = q.as_slice() {
            return Some(format!("The number {from} does not fit into the type {to}: it becomes {becomes}. Use a larger type, such as long."));
        }
    }
    if m.starts_with("integer overflow in expression") {
        let result = second.map_or(String::new(), |r| format!(": it becomes {r}"));
        return Some(format!("The result is too large for the type {first}{result}. Write L after the first number, for example 60L * 1000."));
    }
    if m.contains("is used uninitialized") {
        return Some(format!(
            "{first} is used before it has a value. Give it one where it is made, for example: = 0"
        ));
    }
    if m.starts_with("operation on") && m.contains("may be undefined") {
        return Some(format!(
            "{first} is changed twice in this line. Write only {first}++ or {first} = {first} + 1."
        ));
    }
    if m.starts_with("array subscript") && m.contains("is above array bounds of") {
        let size = quoted(m)
            .last()
            .and_then(|t| t.rsplit('[').next())
            .and_then(|t| t.trim_end_matches(']').parse::<u32>().ok())?;
        return Some(format!(
            "This place of the array does not exist: it has {size} places, numbered 0 to {}.",
            size.saturating_sub(1)
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(code: &'static str, line: u32, column: u32) -> Site<'static> {
        Site {
            code,
            line,
            column,
            other: 0,
        }
    }

    #[test]
    fn signs() {
        let code = "void setup() {\n  pinMode(13, OUTPUT)  // LED\n}\nint a\nint b = 1;\n";
        assert_eq!(
            explain("expected ';' before '}' token", &at(code, 2, 22)).as_deref(),
            Some("A semicolon ; is missing at the end of this line.")
        );
        assert_eq!(
            explain("expected initializer before 'int'", &at(code, 5, 1)).as_deref(),
            Some("A semicolon ; is missing at the end of the line above.")
        );
        let s = Site {
            other: 1,
            ..at(code, 6, 1)
        };
        assert_eq!(
            explain("expected '}' at end of input", &s).as_deref(),
            Some("A closing brace } is missing: the { in line 1 is never closed.")
        );
        assert_eq!(
            explain(
                "expected ')' before '{' token",
                &at("  if (a == HIGH {", 1, 17)
            )
            .as_deref(),
            Some("A closing bracket ) is missing before {")
        );
        assert!(
            explain("expected declaration before '}' token", &Site::default())
                .is_some_and(|t| t.contains("too many"))
        );
        assert!(
            explain("expected unqualified-id before 'if'", &Site::default())
                .is_some_and(|t| t.contains("outside"))
        );
        assert!(explain(
            "expected primary-expression before ')' token",
            &Site::default()
        )
        .is_some_and(|t| t.starts_with("A value is missing")));
    }

    #[test]
    fn follow_ups() {
        let code = "void setup();\n{\n  for (int i = 0, i < 3, i++) {}\n  pinMode(13 OUTPUT);\n}\n";
        assert!(
            explain("expected unqualified-id before '{' token", &at(code, 2, 1)).is_some_and(
                |t| t.starts_with("There is a ; too many at the end of the line above")
            )
        );
        assert!(explain("expected ';' before '<' token", &at(code, 3, 20))
            .is_some_and(|t| t.contains("three parts")));
        assert!(explain("expected ')' before 'OUTPUT'", &at(code, 4, 13))
            .is_some_and(|t| t.contains("a comma")));
        assert!(explain(
            "invalid preprocessing directive #inclde; did you mean #include?",
            &Site::default()
        )
        .is_some_and(|t| t.contains("Did you mean #include?")));
        assert!(explain(
            "'Void' does not name a type; did you mean 'void'?",
            &Site::default()
        )
        .is_some_and(|t| t.contains("Write it as void")));
        assert!(explain("'include' does not name a type", &Site::default())
            .is_some_and(|t| t.contains("sign #")));
    }

    #[test]
    fn unknown_names() {
        let code =
            "void setup() {\n  int count = 0;\n}\nvoid loop() {\n  count = 1;\n  blink();\n}\n";
        assert!(explain(
            "'digitalwrite' was not declared in this scope; did you mean 'digitalWrite'?",
            &Site::default()
        )
        .is_some_and(|t| t.contains("Write it as digitalWrite")));
        assert!(explain("'Servo' does not name a type", &Site::default())
            .is_some_and(|t| t.contains("#include <Servo.h>")));
        assert!(
            explain("'count' was not declared in this scope", &at(code, 5, 3))
                .is_some_and(|t| t.contains("above setup()"))
        );
        assert!(
            explain("'blink' was not declared in this scope", &at(code, 6, 3))
                .is_some_and(|t| t.contains("no function"))
        );
        assert_eq!(
            explain(
                "'class HardwareSerial' has no member named 'printn'; did you mean 'print'?",
                &at("  Serial.printn(5);", 1, 10)
            )
            .as_deref(),
            Some("Serial has no 'printn'. Did you mean print?")
        );
        let twice = Site {
            other: 3,
            ..Site::default()
        };
        assert!(explain("redefinition of 'void setup()'", &twice)
            .is_some_and(|t| t.starts_with("setup() is there twice: the first one is in line 3")));
        // The ATmega cores have a constant LED of their own.
        assert!(
            explain("conflicting declaration 'int LED'", &Site::default())
                .is_some_and(|t| t.contains("already use the name LED") && t.contains("my_LED"))
        );
    }

    #[test]
    fn calls() {
        assert_eq!(
            explain(
                "too few arguments to function 'void digitalWrite(uint8_t, uint8_t)'",
                &Site::default()
            )
            .as_deref(),
            Some("digitalWrite() needs 2 values between its brackets, with a comma between them.")
        );
        assert!(explain(
            "too many arguments to function 'long unsigned int millis()'",
            &Site::default()
        )
        .is_some_and(|t| t.starts_with("millis() takes no value")));
        assert!(explain(
            "invalid conversion from 'const char*' to 'int' [-fpermissive]",
            &Site::default()
        )
        .is_some_and(|t| t.starts_with("This is text")));
        assert!(explain("overflow in conversion from 'long int' to 'int' changes value from '70000' to '4464' [-Woverflow]", &Site::default()).is_some_and(|t| t.contains("70000") && t.contains("4464")));
        assert_eq!(
            explain("something the list does not know", &Site::default()),
            None
        );
    }
}
