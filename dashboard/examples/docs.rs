//! Writes the documentation as one page that needs nothing else:
//! `cargo run --example docs -- FILE`.

use base64::{Engine, engine::general_purpose::STANDARD};
use maud::{DOCTYPE, PreEscaped, html};
use warden_dashboard::docs;

const ABOUT: &str = "Documentation en français de Warden, un contrôleur de serveur pour TrackMania Nations Forever. \
    On y cherche une commande, un réglage ou une fonction, avec un sommaire à gauche et une recherche en haut. \
    Manuel, aide, liste des commandes, notes de version.";

fn main() -> std::io::Result<()> {
    let file = std::env::args().nth(1).expect("the file to write");
    let font = format!("data:font/woff2;base64,{}", STANDARD.encode(include_bytes!("../assets/text.woff2")));
    let page = html! {
        (DOCTYPE)
        html lang="fr" {
            head {
                meta charset="utf-8";
                title { "Documentation de Warden" }
                meta name="claude:search" content=(ABOUT);
                meta name="viewport" content="width=device-width, initial-scale=1";
                style { (PreEscaped(docs::STYLE.replace("/text.woff2", &font))) }
            }
            body {
                (docs::DOCS.body(None))
                script { (PreEscaped(docs::SCRIPT)) }
            }
        }
    };
    std::fs::write(file, page.into_string())
}
