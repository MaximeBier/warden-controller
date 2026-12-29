//! Writes the special characters as one page that needs nothing else:
//! `cargo run --example characters -- FILE 00A1-00AC,0E3F "What is missing"`.

use base64::{Engine, engine::general_purpose::STANDARD};
use maud::{DOCTYPE, PreEscaped, html};
use warden_dashboard::{characters, docs};

const ABOUT: &str = "Caractères spéciaux que TrackMania Nations Forever sait afficher, rangés par catégorie : symboles, \
    crochets, accents, lettres latines, grec, cyrillique, japonais. On clique pour copier et composer un pseudo.";

/// Where a page can be replaced while it is open, the text being written stays.
const KEEP: &str = r#"{
  const hot = window.claude?.hot;
  const text = document.getElementById("text");
  hot?.snapshot(() => ({ text: text.value }));
  hot?.ready?.((data) => (text.value ||= data?.text ?? ""));
}"#;

fn main() -> std::io::Result<()> {
    let mut arguments = std::env::args().skip(1);
    let file = arguments.next().expect("the file to write");
    let good = arguments.next().and_then(|a| characters::ranges(&a)).expect("the codes of the characters");
    let missing = arguments.next();
    let font = format!("data:font/woff2;base64,{}", STANDARD.encode(include_bytes!("../assets/text.woff2")));
    let page = html! {
        (DOCTYPE)
        html lang="fr" {
            head {
                meta charset="utf-8";
                title { "Caractères spéciaux de TMNF" }
                meta name="claude:search" content=(ABOUT);
                meta name="viewport" content="width=device-width, initial-scale=1";
                style { (PreEscaped(docs::STYLE.replace("/text.woff2", &font))) (PreEscaped(characters::STYLE)) }
            }
            body {
                (characters::body(None, &good.into_iter().collect(), missing.as_deref()))
                script { (PreEscaped(characters::SCRIPT)) (PreEscaped(KEEP)) }
            }
        }
    };
    std::fs::write(file, page.into_string())
}
