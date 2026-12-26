//! The ready-made examples that come with the program (File > Examples).
//! Each example is a circuit with its program, plus the program's source code
//! for students to read. They are packed into the program itself, so they
//! work offline and cannot be lost.

use crate::project::{self, Project};
use serde::{Deserialize, Serialize};

const BUNDLE: &str = include_str!("../data/examples.json");

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Bundle {
    boards: Vec<BoardData>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BoardData {
    id: String,
    name: String,
    items: Vec<ItemData>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ItemData {
    id: String,
    title: String,
    project: serde_json::Value,
    source_name: String,
    source: String,
}

/// One example in the menu.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExampleItem {
    pub id: String,
    pub title: String,
    /// What it does, in a line or two.
    pub about: String,
}

/// The examples of one board or chip.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExampleBoard {
    pub id: String,
    pub name: String,
    pub items: Vec<ExampleItem>,
}

/// The source code of an example's program.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExampleSource {
    pub title: String,
    pub name: String,
    pub text: String,
}

fn bundle() -> Result<Bundle, String> {
    serde_json::from_str(BUNDLE)
        .map_err(|e| format!("The built-in examples could not be read: {e}"))
}

fn find<'a>(b: &'a Bundle, board: &str, id: &str) -> Result<&'a ItemData, String> {
    b.boards
        .iter()
        .find(|x| x.id == board)
        .and_then(|x| x.items.iter().find(|i| i.id == id))
        .ok_or_else(|| "This example was not found.".to_string())
}

/// A short hash of a program's code, kept with the program it was built
/// from, so the Code tab knows whether the program is up to date. FNV-1a over
/// the UTF-8 bytes of "lang\ncode", as `codeHash` in the window's code.ts.
pub fn code_hash(lang: &str, code: &str) -> String {
    let mut h: u32 = 0x811c_9dc5;
    for b in lang
        .bytes()
        .chain(std::iter::once(b'\n'))
        .chain(code.bytes())
    {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    format!("{h:08x}")
}

const MCS51_KINDS: [&str; 5] = ["dev-8051", "at89c51", "at89c52", "at89s51", "at89s52"];

/// The Code tab language of an example's source file.
fn lang_of(kind: &str, source_name: &str) -> &'static str {
    let ext = source_name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "py" => "python",
        "ino" | "cpp" => "cpp",
        "a51" | "asm" => "asm51",
        _ if MCS51_KINDS.contains(&kind) => "c51",
        _ => "avrc",
    }
}

/// Programs that came with an example before its code was rewritten: their
/// hash, and the board and the name of the example.
const EARLIER: [(&str, &str, &str); 6] = [
    ("71b75ef8", "arduino-uno", "03-Fade"),
    ("2cf28df4", "arduino-mega", "03-Fade"),
    ("839b594e", "atmega8", "03-Fade"),
    ("fcd98994", "atmega16", "03-Fade"),
    ("502b037d", "atmega32", "03-Fade"),
    ("bdbbdb85", "atmega128", "03-Fade"),
];

fn earlier(program: &str) -> Option<&'static (&'static str, &'static str, &'static str)> {
    let hash = code_hash("hex", program);
    EARLIER.iter().find(|e| e.0 == hash)
}

/// The example that has this program, or had it once: files of examples saved
/// by older versions do not name it. The board's own examples come first.
fn find_program<'a>(b: &'a Bundle, kind: &str, program: &str) -> Option<&'a ItemData> {
    let same = |i: &&ItemData| {
        i.project["parts"].as_array().is_some_and(|l| {
            l.iter()
                .any(|p| p["props"]["program"].as_str() == Some(program))
        })
    };
    let own = b.boards.iter().filter(|x| x.id == kind);
    own.chain(&b.boards)
        .flat_map(|x| &x.items)
        .find(same)
        .or_else(|| {
            let (_, board, id) = earlier(program)?;
            find(b, board, id).ok()
        })
}

/// Gives each board its code for the Code tab. Boards from an example get the
/// example's source; a MicroPython program saved by an older version is its
/// own code. Boards that already have code are left alone.
pub fn attach_code(project: &mut Project) {
    let mut bundle_cache: Option<Option<Bundle>> = None;
    for p in &mut project.parts {
        if p.props.contains_key("code") {
            continue;
        }
        let source = p.props.get("exampleSource").cloned();
        let program = p.props.get("program").cloned();
        if source.is_some() || program.is_some() {
            let b = bundle_cache.get_or_insert_with(|| bundle().ok());
            let Some(b) = b.as_ref() else { continue };
            let item = match (&source, &program) {
                (Some(src), _) => {
                    let (board, id) = src.split_once('/').unwrap_or((src.as_str(), ""));
                    find(b, board, id).ok()
                }
                (None, Some(program)) => find_program(b, &p.kind, program),
                (None, None) => None,
            };
            if let Some(item) = item {
                let lang = lang_of(&p.kind, &item.source_name);
                // An earlier program of the example is not marked as built from
                // this code, so it is built again when it is simulated.
                if program.as_deref().is_some_and(|t| earlier(t).is_none()) {
                    p.props
                        .insert("programOf".into(), code_hash(lang, &item.source));
                }
                p.props.insert("codeLang".into(), lang.into());
                p.props.insert("code".into(), item.source.clone());
                continue;
            }
        }
        let python = p.kind == "pico-w"
            || ((p.kind == "esp32-devkit" || p.kind == "esp8266-nodemcu")
                && p.props
                    .get("programName")
                    .is_some_and(|n| n.to_ascii_lowercase().ends_with(".py")));
        if python {
            if let Some(code) = p.props.get("program").cloned() {
                p.props
                    .insert("programOf".into(), code_hash("python", &code));
                p.props.insert("codeLang".into(), "python".into());
                p.props.insert("code".into(), code);
            }
        }
    }
}

/// The list for the menu, board by board.
pub fn catalogue() -> Result<Vec<ExampleBoard>, String> {
    Ok(bundle()?
        .boards
        .into_iter()
        .map(|b| ExampleBoard {
            id: b.id,
            name: b.name,
            items: b
                .items
                .into_iter()
                .map(|i| ExampleItem {
                    about: about(&i.source),
                    id: i.id,
                    title: i.title,
                })
                .collect(),
        })
        .collect())
}

/// What an example does: the lines below the title in the comment at its start,
/// up to the first empty line.
fn about(source: &str) -> String {
    let lines: Vec<&str> = source
        .lines()
        .map(|l| {
            l.trim()
                .trim_start_matches([';', '*', '/', '"', '#'])
                .trim()
        })
        .skip_while(|l| l.is_empty())
        .skip(1)
        .take_while(|l| !l.is_empty())
        .collect();
    lines.join(" ")
}

/// An example's circuit, ready to open, and its name.
pub fn open(board: &str, id: &str) -> Result<(String, Project), String> {
    let b = bundle()?;
    let item = find(&b, board, id)?;
    let p: Project = serde_json::from_value(item.project.clone())
        .map_err(|_| "This example is damaged.".to_string())?;
    project::validate(&p)?;
    Ok((item.title.clone(), project::upgrade(p)))
}

/// Every example's circuit, with its place in the list as its name.
#[cfg(test)]
pub fn projects() -> Result<Vec<(String, Project)>, String> {
    let mut all = Vec::new();
    for b in bundle()?.boards {
        for i in b.items {
            let p: Project = serde_json::from_value(i.project).map_err(|e| e.to_string())?;
            all.push((format!("{}/{}", b.id, i.id), project::upgrade(p)));
        }
    }
    Ok(all)
}

/// An example's program source code.
pub fn source(board: &str, id: &str) -> Result<ExampleSource, String> {
    let b = bundle()?;
    let item = find(&b, board, id)?;
    Ok(ExampleSource {
        title: item.title.clone(),
        name: item.source_name.clone(),
        text: item.source.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_example_opens_and_has_source() {
        let list = catalogue().expect("catalogue");
        assert!(list.len() >= 11);
        let mut count = 0;
        for b in &list {
            for i in &b.items {
                let (name, p) =
                    open(&b.id, &i.id).unwrap_or_else(|e| panic!("{}/{}: {e}", b.id, i.id));
                assert!(!name.is_empty());
                assert!(
                    i.about.ends_with('.') && (20..200).contains(&i.about.len()),
                    "{}/{}: {:?}",
                    b.id,
                    i.id,
                    i.about
                );
                assert!(!p.parts.is_empty(), "{}/{} has no parts", b.id, i.id);
                let s = source(&b.id, &i.id).expect("source");
                assert!(
                    s.text.contains("public domain"),
                    "{}/{} lacks the header",
                    b.id,
                    i.id
                );
                count += 1;
            }
        }
        assert!(count >= 214, "only {count} examples");
    }

    #[test]
    fn examples_open_with_their_code() {
        for b in catalogue().expect("catalogue") {
            for i in &b.items {
                let (_, p) = open(&b.id, &i.id).expect("open");
                let s = source(&b.id, &i.id).expect("source");
                let board = p
                    .parts
                    .iter()
                    .find(|q| q.props.contains_key("exampleSource"))
                    .unwrap_or_else(|| panic!("{}/{} has no board", b.id, i.id));
                assert_eq!(board.props.get("code"), Some(&s.text), "{}/{}", b.id, i.id);
                let lang = board.props.get("codeLang").expect("codeLang");
                // The ESP Arduino C++ examples ship code only: it is built on Simulate.
                if !board.props.contains_key("program") {
                    assert!(
                        b.id.ends_with("-arduino"),
                        "{}/{} has no program",
                        b.id,
                        i.id
                    );
                    assert_eq!(lang, "cpp");
                    continue;
                }
                assert_eq!(
                    board.props.get("programOf"),
                    Some(&code_hash(lang, &s.text)),
                    "{}/{}",
                    b.id,
                    i.id
                );
            }
        }
    }

    /// A file saved while the fading LED still had its first code.
    #[test]
    fn files_with_an_earlier_program_get_todays_code() {
        let old = include_str!("../tests/fixtures/old-fade-uno.hex");
        for named in [true, false] {
            let (_, mut p) = open("arduino-uno", "03-Fade").expect("open");
            let s = source("arduino-uno", "03-Fade").expect("source");
            for part in &mut p.parts {
                for key in ["code", "codeLang", "programOf"] {
                    part.props.remove(key);
                }
                if !named {
                    part.props.remove("exampleSource");
                }
                if part.props.contains_key("program") {
                    part.props.insert("program".into(), old.into());
                }
            }
            attach_code(&mut p);
            let board = p.parts.iter().find(|q| q.kind == "arduino-uno");
            let props = &board.expect("board").props;
            assert_eq!(props.get("code"), Some(&s.text));
            assert_eq!(props.get("programOf"), None, "it is built again");
        }
    }

    #[test]
    fn example_files_without_a_name_get_their_code() {
        for (board, id) in [
            ("arduino-uno", "02-Button"),
            ("arduino-nano", "02-Button"),
            ("8051", "01-Blink"),
        ] {
            let (_, mut p) = open(board, id).expect("open");
            let s = source(board, id).expect("source");
            for part in &mut p.parts {
                for key in ["exampleSource", "code", "codeLang", "programOf"] {
                    part.props.remove(key);
                }
            }
            attach_code(&mut p);
            let has_code = p
                .parts
                .iter()
                .any(|q| q.props.get("code") == Some(&s.text) && q.props.contains_key("programOf"));
            assert!(has_code, "{board}/{id}");
        }
    }

    #[test]
    fn code_hash_matches_the_window() {
        // The same values as codeHash() in src/code.ts.
        assert_eq!(code_hash("python", ""), "7fdc6427");
        assert_eq!(code_hash("cpp", "void setup() {}\n"), "5d7b31b2");
        assert_eq!(code_hash("c51", "µ°é"), "9ae4d061");
    }

    #[test]
    fn old_python_program_becomes_code() {
        let mut p: Project = serde_json::from_value(serde_json::json!({
            "format": 2, "breadboard": "half", "wires": [],
            "parts": [{"id": "pico1", "kind": "pico-w", "x": 0, "y": 0, "rotation": 0,
                       "props": {"program": "print(1)\n", "programName": "main.py"}}]
        }))
        .expect("project");
        attach_code(&mut p);
        assert_eq!(
            p.parts[0].props.get("code").map(String::as_str),
            Some("print(1)\n")
        );
        assert_eq!(
            p.parts[0].props.get("codeLang").map(String::as_str),
            Some("python")
        );
    }

    #[test]
    fn unknown_example_is_an_error() {
        assert!(open("nothing", "x").is_err());
        assert!(source("esp32", "nothing").is_err());
    }
}
