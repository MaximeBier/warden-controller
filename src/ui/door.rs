//! What strangers see while they wait for a member.

use super::{
    Door, GAME_LINK, Slot,
    manialink::{Page, quad},
    skin::Skin,
};

const WIDTH: f32 = 63.0;
const TITLE: f32 = 4.5;
/// The game gives this size to the white button.
const BUTTON: (f32, f32) = (25.4, 3.3);
/// From the middle of the window to the middle of a button.
const ASIDE: f32 = 13.6;
const FIRST_LINE: f32 = -15.8;
const LINE: f32 = 4.8;

pub(super) fn draw(skin: Option<&'static Skin>, door: &Door) -> String {
    let lines = door.servers.len().div_ceil(2);
    let has_more = lines > 0 || !door.others.is_empty();
    let height = if lines > 0 { 17.2 + lines as f32 * LINE } else { 11.5 + f32::from(has_more) * 3.8 };
    let mut page = Page::dressed(Slot::Window, skin);
    page.open("frame", &[("posn", &format!("{} 30 20", -WIDTH / 2.0))]);
    quad(&mut page, (0.0, 0.0, 0.0), (WIDTH, height), ("Bgs1InRace", "BgWindow1"), None);
    quad(&mut page, (0.7, -0.7, 0.1), (WIDTH - 1.4, TITLE), ("Bgs1InRace", "BgTitle2"), None);
    quad(&mut page, (1.6, -0.9, 0.2), (4.0, 4.0), ("Icons128x128_1", "Padlock"), None);
    page.add(
        "label",
        &[("posn", &"6.4 -1.6 0.2"), ("sizen", &"40 3"), ("style", &"TextTitle2"), ("text", &"Private server")],
    );
    let mut say = |y: f32, text: &str| {
        page.add(
            "label",
            &[
                ("posn", &format!("{} {y} 0.2", WIDTH / 2.0)),
                ("sizen", &format!("{} 3", WIDTH - 4.0)),
                ("halign", &"center"),
                ("style", &"TextTitle3"),
                ("text", &text),
            ],
        );
    };
    say(-7.4, "You can only play here while a member is on this server.");
    if lines > 0 {
        say(-11.2, "$cccUntil then, join another one:");
    } else if has_more {
        say(-11.2, &format!("$cccPublic servers: {}", door.others));
    }
    // The button is white in every theme.
    page.raw = true;
    for (n, (name, login)) in door.servers.iter().enumerate() {
        let alone = n + 1 == door.servers.len() && n % 2 == 0;
        let aside = if alone { 0.0 } else { ASIDE * if n % 2 == 0 { -1.0 } else { 1.0 } };
        let (x, y) = (WIDTH / 2.0 + aside, FIRST_LINE - (n / 2) as f32 * LINE);
        page.add(
            "label",
            &[
                ("posn", &format!("{x:.2} {y:.2} 0.2")),
                ("halign", &"center"),
                ("style", &"CardButtonMedium"),
                ("text", name),
            ],
        );
        // The game did not follow a link to a server from the button itself, but does from this.
        page.add(
            "label",
            &[
                ("posn", &format!("{:.2} {y:.2} 0.4", x - BUTTON.0 / 2.0)),
                ("sizen", &format!("{} {}", BUTTON.0, BUTTON.1)),
                ("focusareacolor1", &"0000"),
                ("focusareacolor2", &"fff4"),
                ("manialink", &format!("{GAME_LINK}#join={login}")),
                ("text", &" "),
            ],
        );
    }
    page.close("frame");
    page.finish()
}
