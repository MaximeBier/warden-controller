//! The documentation of Warden, from the files of `../docs`, and the guide of
//! the game for developers, from `../guide`: each one page with a table of
//! contents and a search.

use crate::page::logo;
use maud::{DOCTYPE, Markup, PreEscaped, html};
use pulldown_cmark::{CowStr, Event, Options, Parser, Tag, TagEnd};
use std::sync::OnceLock;

/// An address after `#`, and the file.
type Source = (&'static str, &'static str);

macro_rules! source {
    ($name:literal) => {
        source!("docs", $name)
    };
    ($folder:literal, $name:literal) => {
        ($name, include_str!(concat!("../../", $folder, "/", $name, ".md")))
    };
}

/// Some files read as one page.
pub struct Book {
    name: &'static str,
    /// Where no page of Warden stands around it.
    title: &'static str,
    /// The language of its files. What stands around them is in French.
    lang: &'static str,
    search: &'static str,
    /// Other pages of the site, at the top of the table of contents.
    beside: &'static [(&'static str, &'static str)],
    /// In the order of the table of contents.
    groups: &'static [(&'static str, &'static [Source])],
    /// Stands before the files in the text to copy.
    index: &'static str,
    text: OnceLock<String>,
    page: OnceLock<String>,
}

/// `/docs`
pub static DOCS: Book = Book {
    name: "Documentation",
    title: "Documentation de Warden",
    lang: "fr",
    search: "Chercher une commande, un réglage…",
    beside: &[("/guide", "Guide TMNF"), ("/characters", "Caractères spéciaux")],
    groups: &[
        (
            "Jouer",
            &[
                source!("README"),
                source!("commandes"),
                source!("records"),
                source!("circuits"),
                source!("semaine"),
                source!("ecran"),
                source!("statistiques"),
                source!("joueurs"),
            ],
        ),
        (
            "Gérer",
            &[
                source!("administration"),
                source!("discord"),
                source!("tableau-de-bord"),
                source!("services"),
                source!("reglages"),
                source!("installation"),
            ],
        ),
        ("Comprendre", &[source!("differences"), source!("versions")]),
    ],
    index: include_str!("../../docs/llms.txt"),
    text: OnceLock::new(),
    page: OnceLock::new(),
};

/// `/guide`
pub static GUIDE: Book = Book {
    name: "Guide TMNF",
    title: "Guide TMNF",
    lang: "en",
    search: "Chercher dans le guide…",
    beside: &[("/docs", "Documentation de Warden"), ("/characters", "Caractères spéciaux")],
    groups: &[
        (
            "Le serveur",
            &[
                source!("guide", "README"),
                source!("guide", "00-create-a-server"),
                source!("guide", "01-controller"),
                source!("guide", "02-server"),
                source!("guide", "03-xmlrpc"),
                source!("guide", "04-callbacks-players"),
                source!("guide", "05-tracks-modes"),
            ],
        ),
        ("L'écran", &[source!("guide", "06-manialinks"), source!("guide", "07-text")]),
        ("Les fichiers", &[source!("guide", "08-gbx"), source!("guide", "09-trajectories")]),
        (
            "Les services",
            &[source!("guide", "10-dedimania"), source!("guide", "11-services"), source!("guide", "12-coppers")],
        ),
        (
            "Aide-mémoire",
            &[source!("guide", "13-pitfalls"), source!("guide", "14-open-questions"), source!("guide", "15-sources")],
        ),
    ],
    index: "",
    text: OnceLock::new(),
    page: OnceLock::new(),
};
pub const STYLE: &str = include_str!("../assets/docs.css");
pub const SCRIPT: &str = include_str!("../assets/docs.js");

struct Article {
    name: String,
    title: String,
    /// Address and text of its parts.
    parts: Vec<(String, String)>,
    body: String,
}

/// `0.9` or `0.9.0`
fn version(text: &str) -> Option<(u32, u32)> {
    let mut numbers = text.split('.').map(|n| n.parse().ok());
    Some((numbers.next()??, numbers.next()??))
}

/// The address of a heading, as GitHub makes it.
fn anchor(title: &str) -> String {
    let kept = title.to_lowercase().chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).collect::<String>();
    kept.replace(' ', "-")
}

/// Only letters of the English alphabet: some places take no others after `#`.
fn plain(anchor: &str) -> String {
    let letter = |c: char| match c {
        'à' | 'â' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' => 'i',
        'ô' => 'o',
        'ù' | 'û' => 'u',
        'ç' => 'c',
        c => c,
    };
    anchor.chars().map(letter).filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect()
}

fn address(page: &str, part: &str) -> String {
    let page = page.to_lowercase();
    if part.is_empty() { page } else { format!("{page}-{}", plain(part)) }
}

/// `commandes.md#votes` as an address inside the page.
fn link(target: &str, from: &str) -> String {
    let (file, part) = target.split_once('#').unwrap_or((target, ""));
    match file.strip_suffix(".md") {
        Some(page) => format!("#{}", address(page, part)),
        None if file.is_empty() => format!("#{}", address(from, part)),
        None => target.to_owned(),
    }
}

fn words(events: &[Event]) -> String {
    let word = |e: &Event| match e {
        Event::Text(t) | Event::Code(t) => t.to_string(),
        Event::SoftBreak => " ".into(),
        _ => String::new(),
    };
    events.iter().map(word).collect()
}

/// When a thing came, and whether it is still to come.
fn badge(number: &str, in_use: (u32, u32)) -> Option<Markup> {
    let later = version(number)? > in_use;
    Some(html! { span.version.later[later] { (number) @if later { " à venir" } } })
}

/// What the page is made of.
struct Out<'a>(Vec<Event<'a>>);

impl Out<'_> {
    fn put(&mut self, html: String) {
        self.0.push(Event::Html(CowStr::from(html)));
    }
}

fn article(&(name, text): &Source, in_use: (u32, u32)) -> Article {
    let events: Vec<Event> = Parser::new_ext(text, Options::ENABLE_TABLES).collect();
    let mut out = Out(Vec::new());
    let (mut title, mut parts) = (String::new(), Vec::new());
    // Of the table being read.
    let (mut heads, mut head, mut column): (Vec<String>, bool, usize) = (Vec::new(), false, 0);
    let mut i = 0;
    while i < events.len() {
        let end = |tag: TagEnd| events[i..].iter().position(|e| *e == Event::End(tag)).map_or(events.len(), |n| i + n);
        match &events[i] {
            Event::Start(Tag::Heading { level, .. }) => {
                let end = end(TagEnd::Heading(*level));
                let inside = words(&events[i + 1..end]);
                let level = *level as usize;
                let id = if level == 1 { address(name, "") } else { address(name, &anchor(&inside)) };
                if level == 1 {
                    title.clone_from(&inside);
                } else if level == 2 {
                    parts.push((id.clone(), inside.clone()));
                }
                // The address of a page is that of its article.
                let id = (level > 1).then_some(id);
                out.put(match level {
                    1 => html! { h2 { (inside) } },
                    2 => html! { h3 id=[id.as_deref()] { a href=[id.as_ref().map(|i| format!("#{i}"))] { (inside) } } },
                    _ => html! { h4 id=[id.as_deref()] { a href=[id.as_ref().map(|i| format!("#{i}"))] { (inside) } } },
                }
                .into_string());
                i = end;
            }
            Event::Start(Tag::Emphasis) => {
                let end = end(TagEnd::Emphasis);
                let inside = words(&events[i + 1..end]);
                let number = inside.strip_prefix('(').and_then(|n| n.strip_suffix(')'));
                match number.and_then(|n| badge(n, in_use)) {
                    Some(badge) => {
                        out.put(badge.into_string());
                        i = end;
                    }
                    None => out.put("<em>".into()),
                }
            }
            Event::End(TagEnd::Emphasis) => out.put("</em>".into()),
            Event::Start(Tag::Link { dest_url, .. }) => {
                let target = link(dest_url, name);
                out.put(format!("<a href=\"{}\">", html! { (target) }.into_string()));
            }
            Event::End(TagEnd::Link) => out.put("</a>".into()),
            Event::Start(Tag::Table(columns)) => {
                heads.clear();
                out.put(format!("<table class=\"of-{}\">", columns.len()));
            }
            Event::End(TagEnd::Table) => out.put("</tbody></table>".into()),
            Event::Start(Tag::TableHead) => {
                (head, column) = (true, 0);
                out.put("<thead><tr>".into());
            }
            Event::End(TagEnd::TableHead) => {
                head = false;
                out.put("</tr></thead><tbody>".into());
            }
            Event::Start(Tag::TableRow) => {
                column = 0;
                out.put("<tr>".into());
            }
            Event::End(TagEnd::TableRow) => out.put("</tr>".into()),
            Event::Start(Tag::TableCell) => {
                let end = end(TagEnd::TableCell);
                let inside = words(&events[i + 1..end]);
                if head {
                    out.put(html! { th { (inside) } }.into_string());
                    heads.push(inside);
                    i = end;
                } else {
                    let name = heads.get(column).map_or("", String::as_str);
                    // On a phone, the name of the column stands before the value.
                    out.put(format!("<td data-of=\"{}\">", html! { (name) }.into_string()));
                    if name == "Depuis"
                        && let Some(badge) = badge(&inside, in_use)
                    {
                        out.put(format!("{}</td>", badge.into_string()));
                        i = end;
                    }
                }
                column += 1;
            }
            Event::End(TagEnd::TableCell) => out.put("</td>".into()),
            event => out.0.push(event.clone()),
        }
        i += 1;
    }
    let mut body = String::new();
    pulldown_cmark::html::push_html(&mut body, out.0.into_iter());
    Article { name: address(name, ""), title, parts, body }
}

impl Book {
    fn sources(&self) -> impl Iterator<Item = &'static Source> {
        self.groups.iter().flat_map(|(_, files)| *files)
    }

    /// Everything as one text, the index first.
    fn text(&self) -> &str {
        self.text.get_or_init(|| {
            let files = self.sources().map(|(name, text)| format!("<!-- {name}.md -->\n\n{}", text.trim()));
            let index = Some(self.index.trim().to_owned()).filter(|i| !i.is_empty());
            index.into_iter().chain(files).collect::<Vec<_>>().join("\n\n")
        })
    }

    /// The version that `versions.md` says is in use, such as `(0, 9)`.
    fn in_use(&self) -> (u32, u32) {
        let versions = self.sources().find(|(name, _)| *name == "versions").map_or("", |(_, text)| text);
        let line = versions.lines().find(|l| l.starts_with("En service")).unwrap_or("");
        line.split("**").nth(1).and_then(version).unwrap_or((u32::MAX, 0))
    }

    fn articles(&self) -> Vec<(&'static str, Vec<Article>)> {
        let in_use = self.in_use();
        self.groups.iter().map(|(title, files)| (*title, files.iter().map(|f| article(f, in_use)).collect())).collect()
    }

    /// What stands around the text, on the site and in a page of its own.
    pub fn body(&self, home: Option<&str>) -> Markup {
        let groups = self.articles();
        html! {
            header {
                @if let Some(home) = home { a.home href=(home) { (logo()) span { "Warden" } } }
                h1 { a href="#readme" { @if home.is_some() { (self.name) } @else { (self.title) } } }
                form #search role="search" {
                    input #q type="search" placeholder=(self.search) aria-label="Chercher" autocomplete="off";
                }
                button #menu type="button" aria-expanded="false" aria-controls="contents" { "Sommaire" }
            }
            div.columns {
                nav #contents aria-label="Sommaire" {
                    @if home.is_some() {
                        h2 { "À garder sous la main" }
                        ul { @for (address, title) in self.beside { li { a href=(address) { (title) } } } }
                    }
                    @for (title, articles) in &groups {
                        h2 { (title) }
                        ul {
                            @for a in articles {
                                li {
                                    @if a.name == "readme" { a href="#readme" { "Accueil" } }
                                    @else { a href=(format!("#{}", a.name)) lang=(self.lang) { (a.title) } }
                                    ul lang=(self.lang) { @for (id, title) in &a.parts { li { a href=(format!("#{id}")) { (title) } } } }
                                }
                            }
                        }
                    }
                    button #copy type="button" { "Copier tout le texte pour une IA" }
                }
                main {
                    section #results hidden aria-live="polite" {}
                    @for a in groups.iter().flat_map(|(_, articles)| articles) {
                        article id=(a.name) lang=(self.lang) data-title=(if a.name == "readme" { "Accueil" } else { &a.title }) { (PreEscaped(&a.body)) }
                    }
                }
            }
            // Read by the button that copies it. It is text, and never runs.
            script #source type="text/markdown" { (PreEscaped(self.text().replace("</", "<\\/"))) }
        }
    }

    pub fn page(&self) -> &str {
        self.page.get_or_init(|| {
            html! {
                (DOCTYPE)
                html lang="fr" data-theme="dark" {
                    head {
                        meta charset="utf-8";
                        meta name="viewport" content="width=device-width, initial-scale=1";
                        meta name="robots" content="noindex, nofollow";
                        meta name="theme-color" content="#1b1c1e";
                        title { (self.title) }
                        link rel="stylesheet" href="/docs.css";
                        link rel="icon" href="/icon.svg";
                        script src="/docs.js" defer {}
                    }
                    body { (self.body(Some("/"))) }
                }
            }
            .into_string()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const BOOKS: [(&Book, &str); 2] = [(&DOCS, "../docs"), (&GUIDE, "../guide")];

    #[test]
    fn every_file_is_there() {
        for (book, folder) in BOOKS {
            let known: HashSet<String> = book.sources().map(|(name, _)| format!("{name}.md")).collect();
            for file in std::fs::read_dir(folder).unwrap() {
                let name = file.unwrap().file_name().into_string().unwrap();
                assert!(name == "llms.txt" || known.contains(&name), "{folder}/{name} is missing in its book");
                // Each of the two has a list of its files for those who read them without this page.
                let list = if book.index.is_empty() { book.sources().next().unwrap().1 } else { book.index };
                let listed = name == "llms.txt" || list == book.sources().next().unwrap().1 && name == "README.md";
                assert!(listed || list.contains(&format!("]({name})")), "{folder}/{name} is missing in the list");
            }
        }
    }

    #[test]
    fn links_lead_somewhere() {
        for (book, _) in BOOKS {
            // As GitHub reads them, accents included.
            let mut there = HashSet::new();
            for (name, text) in book.sources() {
                there.insert(format!("{name}.md"));
                let titles = text.lines().filter_map(|l| l.strip_prefix("## ").or_else(|| l.strip_prefix("### ")));
                there.extend(titles.map(|t| format!("{name}.md#{}", anchor(&t.replace('`', "")))));
            }
            for (name, text) in book.sources() {
                for event in Parser::new(text) {
                    let Event::Start(Tag::Link { dest_url, .. }) = event else { continue };
                    let target =
                        if dest_url.starts_with('#') { format!("{name}.md{dest_url}") } else { dest_url.to_string() };
                    // Only the guide has sources elsewhere.
                    let elsewhere = book.lang == "en" && target.starts_with("https://");
                    assert!(elsewhere || there.contains(&target), "{name}: {target}");
                }
            }
            let page = book.page();
            // The text to copy and the examples of code hold addresses which are only words.
            let shown = page.split("<script id=\"source\"").next().unwrap();
            let tags = || shown.split('<').filter_map(|s| s.split('>').next());
            let of = |start: &'static str| tags().filter_map(move |t| t.split(start).nth(1)?.split('"').next());
            let ids: Vec<&str> = of(" id=\"").collect();
            assert_eq!(ids.len(), ids.iter().collect::<HashSet<_>>().len(), "an address is there twice");
            assert!(ids.len() > 50, "{ids:?}");
            for target in of("href=\"#") {
                assert!(ids.contains(&target), "{target}");
            }
        }
    }

    #[test]
    fn lines_of_a_table_have_as_many_cells() {
        for (name, text) in BOOKS.iter().flat_map(|(book, _)| book.sources()) {
            let mut before = None;
            for line in text.lines() {
                let cells = line.starts_with('|').then(|| line.replace("\\|", "").matches('|').count());
                assert!(before.is_none() || cells.is_none() || before == cells, "{name}: {line}");
                before = cells;
            }
        }
    }

    #[test]
    fn every_source_of_the_guide_has_its_address() {
        // Without its address, `[methods]` stays as it is written.
        let page = GUIDE.page();
        let start = page.find("<main>").unwrap();
        let shown = &page[start..page.find("</main>").unwrap()];
        for (name, text) in GUIDE.sources() {
            for key in text.lines().filter_map(|l| l.strip_prefix('[')?.split_once("]: ")).map(|(key, _)| key) {
                assert!(!shown.contains(&format!("[{key}]")), "{name}: [{key}]");
            }
        }
    }

    #[test]
    fn the_guide_is_about_no_server_in_particular() {
        for (name, text) in GUIDE.sources() {
            let text = text.to_lowercase();
            for word in ["warden", "tmrpg", "faw_"] {
                assert!(!text.contains(word), "{name}: {word}");
            }
            let mut words = text.split(|c: char| !c.is_ascii_digit() && c != '.').map(|w| w.trim_matches('.'));
            assert!(!words.any(|w| w.parse::<std::net::Ipv4Addr>().is_ok()), "{name}: an address");
        }
    }

    #[test]
    fn versions_become_badges() {
        let source = ("x", "# T\n\nNew. *(0.9)* Newer. *(0.10)* *word*\n\n| A | Depuis |\n|---|---|\n| `a` | 0.10 |\n");
        let body = article(&source, (0, 9)).body;
        assert!(body.contains(r#"<span class="version">0.9</span>"#), "{body}");
        assert_eq!(body.matches(r#"<span class="version later">0.10 à venir</span>"#).count(), 2, "{body}");
        assert!(body.contains("<em>word</em>"), "{body}");
        assert_ne!(DOCS.in_use(), (u32::MAX, 0));
    }
}
