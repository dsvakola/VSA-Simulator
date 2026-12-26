//! Builds one sketch for an ESP board (VSA_ESP_BUNDLE, VSA_ESP_KIND, VSA_ESP_SKETCH)
//! and writes the image to VSA_ESP_OUT. For checking the bundles by hand.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;
use vra_build::avr::{build, Lang, Options, Target};

#[test]
fn build_one_esp_sketch() {
    let (Ok(bundle), Ok(kind), Ok(sketch), Ok(out)) = (
        std::env::var("VSA_ESP_BUNDLE"),
        std::env::var("VSA_ESP_KIND"),
        std::env::var("VSA_ESP_SKETCH"),
        std::env::var("VSA_ESP_OUT"),
    ) else {
        return;
    };
    let bundle = PathBuf::from(bundle);
    let cache = std::env::temp_dir().join("vsa-esp-test-cache");
    let target = Target::for_kind(&kind).expect("target");
    let code = std::fs::read_to_string(sketch).expect("sketch");
    let cancel = AtomicBool::new(false);
    let o = Options {
        bundle: &bundle,
        cache: &cache,
        target: &target,
        lang: Lang::Arduino,
        code: &code,
        hz: target.fixed_hz.unwrap_or(0),
        cancel: &cancel,
    };
    let t = Instant::now();
    let b = build(&o, &|s, f| eprintln!("{s:?} {f:.2}")).unwrap_or_else(|e| panic!("{e:?}"));
    eprintln!(
        "built in {:?}: flash {} ram {}",
        t.elapsed(),
        b.flash,
        b.ram
    );
    std::fs::write(out, b.image.expect("image")).expect("write");
}
