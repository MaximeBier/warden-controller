//! The special characters that the game can show, as ticked in `/chars`, by
//! kind. A click copies one, and adds it to a text to be copied.

use maud::{DOCTYPE, Markup, html};
use std::{collections::HashSet, ops::RangeInclusive};

pub const STYLE: &str = include_str!("../assets/characters.css");
pub const SCRIPT: &str = include_str!("../assets/characters.js");

type Ranges = &'static [(u32, u32)];

/// Its title, and what is there of it.
type Part = (&'static str, Vec<char>);

struct Kind {
    /// Its address after `#`.
    id: &'static str,
    title: &'static str,
    note: &'static str,
    /// A title, or none when there is only one, and what it holds. The first
    /// place that takes a character keeps it.
    parts: &'static [(&'static str, Ranges)],
}

/// Combining signs. They need a letter to stand on.
const ACCENTS: &str = "accents";
/// By the letter they come from.
const LATIN: &str = "latin";

/// Arrows, stars, hearts and other symbols.
const STARS: RangeInclusive<char> = '\u{2190}'..='\u{2bff}';

/// In the order of the page. Many are not shown by the game: they would find
/// their place here if somebody ticked them.
const KINDS: &[Kind] = &[
    Kind {
        id: "symboles",
        title: "Symboles et petits dessins",
        note: "",
        parts: &[(
            "",
            &[
                (0x3004, 0x3006),
                (0x3012, 0x3013),
                (0x3020, 0x3020),
                (0x3036, 0x3037),
                (0xe4f, 0xe4f),
                (0xe5a, 0xe5b),
                (0x950, 0x950),
                (0x482, 0x482),
                (0xa4, 0xa4),
                (0xa7, 0xa7),
                (0xa9, 0xa9),
                (0xae, 0xae),
                (0xb0, 0xb0),
                (0xb6, 0xb6),
                (0xc6c3, 0xc6c3),
                (0xc720, 0xc720),
                (0x2100, 0x214f),
                (0x2300, 0x23ff),
                (0x2500, 0x27bf),
                (0x2b12, 0x2b2f),
                (0x2b50, 0x2b59),
                (0x1f000, 0x1faff),
            ],
        )],
    },
    Kind {
        id: "fleches",
        title: "Flèches",
        note: "",
        parts: &[("", &[(0x2190, 0x21ff), (0x27f0, 0x27ff), (0x2900, 0x297f), (0x2b00, 0x2b11), (0x2b30, 0x2b4f)])],
    },
    Kind {
        id: "crochets",
        title: "Crochets et guillemets",
        note: "",
        parts: &[(
            "",
            &[
                (0xfe35, 0xfe44),
                (0xfe59, 0xfe5e),
                (0x3008, 0x3011),
                (0x3014, 0x301b),
                (0x301d, 0x301f),
                (0xab, 0xab),
                (0xbb, 0xbb),
                (0x2018, 0x201f),
                (0x2039, 0x203a),
                (0xff08, 0xff09),
                (0xff3b, 0xff3b),
                (0xff3d, 0xff3d),
                (0xff5b, 0xff5b),
                (0xff5d, 0xff5d),
                (0xff1c, 0xff1c),
                (0xff1e, 0xff1e),
                (0xff5f, 0xff60),
                (0xff62, 0xff63),
            ],
        )],
    },
    Kind {
        id: "ponctuation",
        title: "Points, traits et ponctuation",
        note: "",
        parts: &[(
            "",
            &[
                (0xfe30, 0xfe34),
                (0xfe45, 0xfe58),
                (0xfe5f, 0xfe6b),
                (0xb7, 0xb7),
                (0x30fb, 0x30fb),
                (0x3001, 0x3003),
                (0x3030, 0x3035),
                (0x301c, 0x301c),
                (0xff5e, 0xff5e),
                (0x2010, 0x205e),
                (0xa1, 0xa1),
                (0xbf, 0xbf),
                (0xa6, 0xa6),
                (0xff5c, 0xff5c),
                (0x964, 0x965),
                (0xa8, 0xa8),
                (0xaf, 0xaf),
                (0xb4, 0xb4),
                (0xb8, 0xb8),
                (0x374, 0x375),
                (0x37a, 0x37a),
                (0x37e, 0x37e),
                (0x384, 0x385),
                (0x387, 0x387),
                (0x5be, 0x5be),
                (0x5c0, 0x5c0),
                (0x5c3, 0x5c3),
                (0x5f3, 0x5f4),
                (0x309b, 0x309c),
                (0xff01, 0xff07),
                (0xff0a, 0xff0f),
                (0xff1a, 0xff1b),
                (0xff1d, 0xff1d),
                (0xff1f, 0xff20),
                (0xff3e, 0xff40),
                (0xff61, 0xff61),
                (0xff64, 0xff65),
                (0xffe2, 0xffe4),
            ],
        )],
    },
    Kind {
        id: "monnaies",
        title: "Monnaies",
        note: "",
        parts: &[(
            "",
            &[(0xe3f, 0xe3f), (0xa2, 0xa3), (0xa5, 0xa5), (0x20a0, 0x20bf), (0xffe0, 0xffe1), (0xffe5, 0xffe6)],
        )],
    },
    Kind {
        id: "chiffres",
        title: "Chiffres et maths",
        note: "",
        parts: &[(
            "",
            &[
                (0xb9, 0xb9),
                (0xb2, 0xb3),
                (0xbc, 0xbe),
                (0xb1, 0xb1),
                (0xd7, 0xd7),
                (0xf7, 0xf7),
                (0xac, 0xac),
                (0xb5, 0xb5),
                (0xaa, 0xaa),
                (0xba, 0xba),
                (0x3007, 0x3007),
                (0x3021, 0x3029),
                (0xe50, 0xe59),
                (0x966, 0x96f),
                (0xff10, 0xff19),
                (0x2070, 0x209c),
                (0x2150, 0x218b),
                (0x2200, 0x22ff),
                (0x2460, 0x24ff),
            ],
        )],
    },
    Kind {
        id: ACCENTS,
        title: "Accents à poser sur une lettre",
        note: "Ici, ils sont posés sur un « a », mais le « a » n'est pas copié. Écris ta lettre d'abord, puis l'accent. \
            Une couleur entre les deux ne change que l'accent. \
            Si un rond en pointillés apparaît dans ton texte, il vient du navigateur : le jeu ne le montre pas.",
        parts: &[
            (
                "Au-dessus",
                &[
                    (0xe34, 0xe37),
                    (0xe31, 0xe31),
                    (0xe47, 0xe4e),
                    (0x945, 0x948),
                    (0x901, 0x902),
                    (0x951, 0x951),
                    (0x953, 0x954),
                    (0x483, 0x487),
                    (0x5b9, 0x5ba),
                    (0x5bf, 0x5bf),
                    (0x5c1, 0x5c2),
                    (0x300, 0x315),
                    (0x33d, 0x344),
                ],
            ),
            (
                "En dessous",
                &[
                    (0xe38, 0xe3a),
                    (0x941, 0x944),
                    (0x962, 0x963),
                    (0x93c, 0x93c),
                    (0x94d, 0x94d),
                    (0x952, 0x952),
                    (0x5b0, 0x5b8),
                    (0x5bb, 0x5bb),
                    (0x5bd, 0x5bd),
                    (0x316, 0x333),
                ],
            ),
            (
                "À côté ou à travers",
                &[
                    (0x903, 0x903),
                    (0x93e, 0x940),
                    (0x949, 0x94c),
                    (0x5bc, 0x5bc),
                    (0x300, 0x36f),
                    (0x591, 0x5af),
                    (0x64b, 0x65f),
                    (0x955, 0x957),
                    (0x20d0, 0x20f0),
                    (0x3099, 0x309a),
                ],
            ),
        ],
    },
    Kind {
        id: LATIN,
        title: "Lettres latines",
        note: "Rangées d'après la lettre de départ.",
        parts: &[("", &[(0xc0, 0x24f), (0x1e00, 0x1eff)])],
    },
    Kind {
        id: "larges",
        title: "Lettres larges",
        note: "Chacune prend la place d'un caractère japonais. Les chiffres larges sont dans « Chiffres et maths ».",
        parts: &[("", &[(0xff21, 0xff3a), (0xff41, 0xff5a)])],
    },
    Kind { id: "grec", title: "Grec", note: "", parts: &[("", &[(0x370, 0x3ff), (0x1f00, 0x1fff)])] },
    Kind {
        id: "cyrillique",
        title: "Cyrillique",
        note: "",
        parts: &[
            ("Alphabets d'aujourd'hui", &[(0x400, 0x45f)]),
            ("Lettres anciennes", &[(0x460, 0x481)]),
            ("Lettres d'autres langues", &[(0x48a, 0x52f)]),
        ],
    },
    Kind {
        id: "japonais",
        title: "Japonais",
        note: "",
        parts: &[
            ("Hiragana", &[(0x3041, 0x309f)]),
            ("Katakana", &[(0x30a0, 0x30ff), (0x31f0, 0x31ff)]),
            ("Katakana étroits", &[(0xff66, 0xff9f)]),
        ],
    },
    Kind { id: "thai", title: "Thaï et lao", note: "", parts: &[("", &[(0xe01, 0xeff)])] },
    Kind {
        id: "hebreu",
        title: "Hébreu",
        note: "Ces lettres s'écrivent de droite à gauche. Mêlées à d'autres, elles peuvent changer de place.",
        parts: &[("", &[(0x5d0, 0x5f2)])],
    },
    Kind { id: "indien", title: "Indien", note: "", parts: &[("", &[(0x904, 0x97f), (0x985, 0x9b9), (0xb85, 0xbb9)])] },
    Kind {
        id: "coreen",
        title: "Coréen",
        note: "Les morceaux de syllabe peuvent s'assembler quand ils se suivent.",
        parts: &[
            ("Début de syllabe", &[(0x1100, 0x115f)]),
            ("Milieu de syllabe", &[(0x1160, 0x11a7)]),
            ("Fin de syllabe", &[(0x11a8, 0x11ff)]),
            ("Lettres et syllabes", &[(0x3131, 0x318e), (0xac00, 0xd7a3)]),
        ],
    },
    Kind {
        id: "ideogrammes",
        title: "Idéogrammes",
        note: "",
        parts: &[("", &[(0x4e00, 0x9fff), (0x2e80, 0x2fd5), (0xf900, 0xfaff)])],
    },
    Kind { id: "autres", title: "Autres écritures", note: "", parts: &[("", &[(0, 0x10ffff)])] },
];

/// A letter, those made from it, then others that look like it.
const LETTERS: &[(char, &str, &str)] = &[
    ('A', "ÀÁÂÃÄÅÆàáâãäåæĀāĂăĄąǍǎǞǟǠǡǢǣǺǻǼǽȀȁȂȃȦȧȺḀḁẚẠạẢảẤấẦầẨẩẪẫẬậẮắẰằẲẳẴẵẶặ", "ªΆΑάαАаӐӑӒӓӔӕΔΛλДдѦѧค"),
    ('B', "ƀƁƂƃƄƅɃḂḃḄḅḆḇ", "ΒβВвЬьЪъБбѢѣวจ๒"),
    ('C', "ÇçĆćĈĉĊċČčƆƇƈȻȼḈḉ", "¢©ϹСсҪҫςҀҁєϲ८"),
    ('D', "ÐðĎďĐđƉƊƋƌƍǄǅǆǱǲǳȡȸḊḋḌḍḎḏḐḑḒḓ", "Ԁԁδοจ๔"),
    ('E', "ÈÉÊËèéêëĒēĔĕĖėĘęĚěƎƏƐǝȄȅȆȇȨȩɆɇḔḕḖḗḘḙḚḛḜḝẸẹẺẻẼẽẾếỀềỂểỄễỆệ", "ΈΕέεΞξΣЕеЁёЀѐЄєЭэӬӭЗзҼҽҾҿヨ"),
    ('F', "ƑƒḞḟ", "ҒғϜſ£"),
    ('G', "ĜĝĞğĠġĢģƓǤǥǦǧǴǵḠḡ", "Ԍԍ๑Бб"),
    ('H', "ĤĥĦħƕǶȞȟḢḣḤḥḦḧḨḩḪḫẖ", "ΉΗήηНнҢңҤҥӇӈӉӊЋћҺһЧчサ"),
    ('I', "ÌÍÎÏìíîïĨĩĪīĬĭĮįİıĲĳƖƗǀǁǂǃǏǐȈȉȊȋḬḭḮḯỈỉỊị", "¡ΊΙΐίιϊΪІіЇїӀ।エ"),
    ('J', "ĴĵǰȷɈɉ", "Јјϳวし"),
    ('K', "ĶķĸƘƙǨǩḰḱḲḳḴḵ", "ΚκϰКкЌќҚқҜҝҞҟҠҡӃӄ"),
    ('L', "ĹĺĻļĽľĿŀŁłƚƛǇǈǉȴȽḶḷḸḹḺḻḼḽ", "£ιレし"),
    ('M', "ḾḿṀṁṂṃ", "ΜмМϺӍӎ๓"),
    ('N', "ÑñŃńŅņŇňŉŊŋƝƞǊǋǌǸǹȠȵṄṅṆṇṈṉṊṋ", "ΝήηИиЙйЍѝӢӣӤӥПпภกンソ"),
    (
        'O',
        "ÒÓÔÕÖØòóôõöøŌōŎŏŐőŒœƟƠơƢƣǑǒǪǫǬǭǾǿȌȍȎȏȢȣȪȫȬȭȮȯȰȱṌṍṎṏṐṑṒṓỌọỎỏỐốỒồỔổỖỗỘộỚớỜờỞởỠỡỢợ",
        "°ºΌΘΟΦθοόσϕфФОоӦӧӨөӪӫѲѳѺѻ๏๐〇ロの",
    ),
    ('P', "ÞþƤƥƿǷṔṕṖṗ", "¶ΡρРрҎҏ"),
    ('Q', "ȹɊɋ", "ϘϙԚԛҨ"),
    ('R', "ŔŕŖŗŘřƦȐȑȒȓɌɍṘṙṚṛṜṝṞṟ", "®ΓГгґҐЯяѓЃҒғร"),
    ('S', "ßŚśŜŝŞşŠšſƧƨƩƪƼƽƾȘșȿṠṡṢṣṤṥṦṧṨṩẛẞ", "§Ѕѕร"),
    ('T', "ŢţŤťŦŧƫƬƭƮȚțȶȾṪṫṬṭṮṯṰṱẗ", "ΤτТтҬҭ〒テナチて"),
    ('U', "ÙÚÛÜùúûüŨũŪūŬŭŮůŰűŲųƯưƱǓǔǕǖǗǘǙǚǛǜȔȕȖȗɄṲṳṴṵṶṷṸṹṺṻỤụỦủỨứỪừỬửỮữỰự", "µΰμυϋύЦцЏџบฃปひ"),
    ('V', "ƲɅṼṽṾṿ", "νυѴѵѶѷ"),
    ('W', "ŴŵƜẀẁẂẃẄẅẆẇẈẉẘ", "ΏΨΩωώϖШшЩщѠѡѾѿѼѽฟผพฝ"),
    ('X', "ẊẋẌẍ", "×ΧχХхҲҳӼӽӾӿЖжӁӂӜӝ〤メ"),
    ('Y', "ÝýÿŶŷŸƔƳƴȲȳɎɏẎẏẙỲỳỴỵỶỷỸỹ", "¥ΎΥΫΨγύУуЎўӮӯӰӱӲӳҮүҰұЧчӴӵ〆リ"),
    ('Z', "ŹźŻżŽžƵƶƷƸƹƺƻǮǯȜȝȤȥɀẐẑẒẓẔẕ", "ΖζЗзӞӟて"),
];

/// `00A1-00AC,0E3F`
pub fn ranges(text: &str) -> Option<Vec<char>> {
    let code = |t: &str| u32::from_str_radix(t.trim(), 16).ok();
    let mut all = Vec::new();
    for range in text.trim().split(',') {
        let (first, last) = range.split_once('-').unwrap_or((range, range));
        all.extend((code(first)?..=code(last)?).filter_map(char::from_u32));
    }
    Some(all)
}

/// The kind that keeps a character, its part, and its place there.
fn place(c: char) -> (usize, usize, usize) {
    let kinds = KINDS
        .iter()
        .enumerate()
        .flat_map(|(k, kind)| kind.parts.iter().enumerate().map(move |(p, part)| (k, p, part.1)));
    let mut places = kinds.filter_map(|(k, p, ranges)| {
        let range = ranges.iter().position(|r| (r.0..=r.1).contains(&(c as u32)))?;
        Some((k, p, range))
    });
    places.next().expect("the last kind takes everything")
}

/// The letters that one looks like, without capitals.
fn like(c: char) -> String {
    if let wide @ 0xff01..=0xff5e = c as u32 {
        return char::from_u32(wide - 0xfee0).map_or_else(String::new, |c| c.to_lowercase().collect());
    }
    let letters = LETTERS.iter().filter(|(_, from, like)| from.contains(c) || like.contains(c));
    letters.map(|(letter, ..)| letter.to_ascii_lowercase()).collect()
}

fn made_from(c: char) -> Option<char> {
    LETTERS.iter().find(|(_, from, _)| from.contains(c)).map(|(letter, ..)| *letter)
}

fn one(c: char, accent: bool) -> Markup {
    let like = like(c);
    html! {
        button type="button" title=(format!("U+{:04X}", c as u32)) data-c=[accent.then_some(c)] data-like=[(!like.is_empty()).then_some(like)] {
            @match (accent, c) {
                // Alone after a Latin letter, browsers draw them on a dotted
                // circle, but not on this space.
                (true, '\u{903}' | '\u{93e}'..='\u{940}' | '\u{949}'..='\u{94c}') => span.beside { "a" i { "\u{a0}" (c) } },
                (true, '\u{900}'..='\u{97f}') => span.over { "a" i { "\u{a0}" (c) } },
                (true, _) => { "a" (c) }
                (false, _) => (c),
            }
        }
    }
}

/// What stands around the characters, on the site and in a page of its own.
/// `missing` tells what is not there.
pub fn body(home: Option<&str>, good: &HashSet<char>, missing: Option<&str>) -> Markup {
    let mut all: Vec<((usize, usize, usize), char)> = good.iter().map(|&c| (place(c), c)).collect();
    all.sort_unstable();
    let kinds: Vec<(&Kind, Vec<Part>)> = all
        .chunk_by(|a, b| a.0.0 == b.0.0)
        .map(|kind| {
            let parts = kind.chunk_by(|a, b| a.0.1 == b.0.1);
            let kept = &KINDS[kind[0].0.0];
            (kept, parts.map(|p| (kept.parts[p[0].0.1].0, p.iter().map(|(_, c)| *c).collect())).collect())
        })
        .collect();
    let count = |parts: &[Part]| parts.iter().map(|p| p.1.len()).sum::<usize>();
    html! {
        header {
            @if let Some(home) = home { a.home href=(home) { "Documentation" } }
            h1 { a href="#top" { "Caractères spéciaux" } }
            form #search role="search" {
                input #q type="search" placeholder="Une lettre, un mot, un code…" aria-label="Chercher" autocomplete="off" autocapitalize="off" spellcheck="false";
            }
            button #menu type="button" aria-expanded="false" aria-controls="contents" { "Catégories" }
        }
        div.columns {
            nav #contents aria-label="Catégories" {
                ul { @for (kind, parts) in &kinds { li { a href=(format!("#{}", kind.id)) { (kind.title) " " small { (count(parts)) } } } } }
            }
            main #top {
                section #about {
                    @if good.is_empty() {
                        p { "Aucun caractère n'est coché. Ouvre " code { "/chars" } " dans le jeu et clique ceux qui s'affichent bien." }
                    } @else {
                        p { (good.len()) " caractères que tu as vus s'afficher dans le jeu et cochés dans " code { "/chars" } "." @if let Some(missing) = missing { " " (missing) } }
                        p { "Clique un caractère : il est copié, et s'ajoute au texte en bas de la page. Dans la recherche, une lettre ou un mot donne les caractères qui y ressemblent." }
                        @if !good.iter().any(|c| STARS.contains(c)) { p { "Aucune étoile, aucun cœur et aucune flèche n'est coché : le jeu ne semble pas les afficher." } }
                        p { "Le jeu a sa propre police : le dessin peut y être différent, et un accent peut se poser un peu ailleurs." }
                    }
                }
                section #results hidden aria-live="polite" {}
                @for (kind, parts) in &kinds {
                    section.kind id=(kind.id) data-title=(kind.title) {
                        h2 { (kind.title) }
                        @if !kind.note.is_empty() { p { (kind.note) } }
                        @for (title, characters) in parts {
                            @if !title.is_empty() { h3 { (title) } }
                            @if kind.id == LATIN {
                                @let mut sorted: Vec<(Option<char>, char)> = characters.iter().map(|&c| (made_from(c), c)).collect();
                                @let () = sorted.sort_by_key(|(from, c)| (from.is_none(), *from, *c));
                                @for row in sorted.chunk_by(|a, b| a.0 == b.0) {
                                    div.letter { h3 { @if let Some(from) = row[0].0 { (from) } @else { "…" } } div.all { @for (_, c) in row { (one(*c, false)) } } }
                                }
                            } @else {
                                div.all { @for &c in characters { (one(c, kind.id == ACCENTS)) } }
                            }
                        }
                    }
                }
                @if !good.is_empty() {
                    form #compose {
                        label for="text" { "Ton texte" }
                        input #text type="text" dir="ltr" autocomplete="off" autocapitalize="off" spellcheck="false";
                        button #copy type="submit" { "Copier" }
                        button #clear type="button" { "Effacer" }
                        p #said role="status" {}
                    }
                }
            }
        }
    }
}

/// `/characters`
pub fn page(good: &HashSet<char>) -> Markup {
    html! {
        (DOCTYPE)
        html lang="fr" data-theme="dark" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="robots" content="noindex, nofollow";
                meta name="theme-color" content="#1b1c1e";
                title { "Caractères spéciaux" }
                link rel="stylesheet" href="/docs.css";
                link rel="stylesheet" href="/characters.css";
                link rel="icon" href="/icon.svg";
                script src="/characters.js" defer {}
            }
            body { (body(Some("/docs"), good, None)) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn there(text: &str) -> String {
        page(&text.chars().collect()).into_string()
    }

    #[test]
    fn characters_find_their_kind() {
        let page = there("★→「·฿²\u{e34}Àシ웃ßя\u{16a0}");
        let kinds: Vec<&str> =
            page.split("<section class=\"kind\" id=\"").skip(1).filter_map(|s| s.split('"').next()).collect();
        let expected = [
            "symboles",
            "fleches",
            "crochets",
            "ponctuation",
            "monnaies",
            "chiffres",
            ACCENTS,
            LATIN,
            "cyrillique",
            "japonais",
            "autres",
        ];
        assert_eq!(kinds, expected);
        // An accent stands on a letter that is not copied with it.
        assert!(page.contains("title=\"U+0E34\" data-c=\"\u{e34}\">a\u{e34}</button>"), "{page}");
        assert!(page.contains("data-like=\"a\">À<") && page.contains("data-like=\"r\">я<"));
        assert!(!page.contains("id=\"grec\""));
    }

    #[test]
    fn nothing_ticked_says_what_to_do() {
        let page = there("");
        assert!(page.contains("/chars") && !page.contains("id=\"compose\""));
    }

    #[test]
    fn each_latin_letter_has_one_place() {
        let all: Vec<char> = LETTERS.iter().flat_map(|(_, from, _)| from.chars()).collect();
        assert_eq!(all.len(), all.iter().collect::<HashSet<_>>().len());
        let lost: String = ('\u{c0}'..='\u{17f}').filter(|&c| c != '×' && c != '÷' && made_from(c).is_none()).collect();
        assert_eq!(lost, "");
    }

    #[test]
    fn lists_of_codes_are_read() {
        assert_eq!(ranges("0041-0043,00E9").unwrap(), ['A', 'B', 'C', 'é']);
        assert!(ranges("x").is_none());
    }
}
