//! The whole program over HTTP, with a database made by the files of Warden.

mod support;

use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    sync::mpsc::{Receiver, channel},
};
use tempfile::TempDir;
use warden_dashboard::{
    auth::Auth,
    config::{Config, Warden},
    web,
};

const PASSWORD: &str = "correct horse battery";

struct Site {
    dir: TempDir,
    address: SocketAddr,
    _runtime: tokio::runtime::Runtime,
}

struct Answer {
    status: u16,
    head: String,
    body: String,
}

impl Answer {
    fn header(&self, name: &str) -> Option<&str> {
        self.head.lines().filter_map(|l| l.split_once(": ")).find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v)
    }
}

impl Site {
    fn start(fill: impl FnOnce(&std::path::Path)) -> Self {
        Self::open(fill, false)
    }

    /// With a stand-in for Warden, and what it hears.
    fn acting() -> (Self, Receiver<serde_json::Value>) {
        let site = Self::open(|path| support::fill(&support::newest(path)), true);
        let (heard, asked) = channel();
        support::pretend(&site.dir.path().join("w.sock"), move |line| heard.send(line).unwrap());
        (site, asked)
    }

    fn open(fill: impl FnOnce(&std::path::Path), acts: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        fill(&dir.path().join("w.db"));
        let config = Config {
            database: dir.path().join("w.db"),
            data: dir.path().join("data"),
            listen: ([127, 0, 0, 1], 0).into(),
            warden: acts.then(|| Warden { socket: dir.path().join("w.sock"), login: "boss".into() }),
        };
        let auth = Auth::open(&config.data).unwrap();
        auth.set_password(PASSWORD).unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let listener = runtime.block_on(tokio::net::TcpListener::bind(config.listen)).unwrap();
        let address = listener.local_addr().unwrap();
        runtime.spawn(async move { axum::serve(listener, web::router(&config, auth)).await });
        Self { dir, address, _runtime: runtime }
    }

    fn database(&self) -> PathBuf {
        self.dir.path().join("w.db")
    }

    fn send(&self, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> Answer {
        let mut stream = TcpStream::connect(self.address).unwrap();
        let mut text = format!("{method} {path} HTTP/1.1\r\nHost: site\r\nConnection: close\r\n");
        for (name, value) in headers {
            text += &format!("{name}: {value}\r\n");
        }
        if method == "POST" {
            text += &format!("Content-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n", body.len());
        }
        stream.write_all(format!("{text}\r\n{body}").as_bytes()).unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        // A picture is not text, and nobody looks at it here.
        let answer = String::from_utf8_lossy(&answer);
        let (head, body) = answer.split_once("\r\n\r\n").unwrap();
        Answer { status: head[9..12].parse().unwrap(), head: head.to_owned(), body: body.to_owned() }
    }

    fn try_password(&self, password: &str, from: &str) -> Answer {
        let headers = [("Origin", "https://site"), ("X-Forwarded-For", from)];
        self.send("POST", "/sign-in", &headers, &format!("username=warden&password={}", password.replace(' ', "+")))
    }

    fn cookie(&self) -> String {
        let answer = self.try_password(PASSWORD, "192.0.2.50");
        assert_eq!(answer.status, 303);
        let cookie = answer.header("set-cookie").unwrap();
        for part in ["__Host-session=", "; Secure", "; HttpOnly", "; SameSite=Lax", "; Path=/"] {
            assert!(cookie.contains(part), "{cookie}");
        }
        cookie.split(';').next().unwrap().to_owned()
    }

    /// Sends a form of the page, with its key.
    fn act(&self, cookie: &str, form: &str) -> Answer {
        let page = self.page(cookie, "/");
        let key = page.split("name=\"key\" value=\"").nth(1).unwrap().split('"').next().unwrap();
        self.send("POST", "/do", &[("Origin", "https://site"), ("Cookie", cookie)], &format!("key={key}&{form}"))
    }

    fn page(&self, cookie: &str, path: &str) -> String {
        let answer = self.send("GET", path, &[("Cookie", cookie)], "");
        assert_eq!(answer.status, 200, "{}", answer.body);
        answer.body
    }
}

fn part<'a>(page: &'a str, id: &str) -> &'a str {
    page.split(&format!("<section id=\"{id}\"")).nth(1).unwrap().split("</section>").next().unwrap()
}

#[test]
fn nothing_shows_without_the_password() {
    let site = Site::start(|path| support::fill(&support::newest(path)));
    for path in ["/", "/?view=logs", "/?player=boss"] {
        let answer = site.send("GET", path, &[("Cookie", "__Host-session=guess")], "");
        assert_eq!(answer.status, 401);
        assert!(!answer.body.contains("Leo") && !answer.body.contains("old_"));
        assert!(answer.header("content-security-policy").unwrap().starts_with("default-src 'none'"));
        assert_eq!(answer.header("cache-control"), Some("no-store"));
    }
    // A form sent by another site, or by nobody knows whom.
    let body = "password=correct+horse+battery";
    assert_eq!(site.send("POST", "/sign-in", &[("Origin", "https://elsewhere")], body).status, 403);
    assert_eq!(site.send("POST", "/sign-in", &[], body).status, 403);

    for _ in 0..3 {
        assert_eq!(site.try_password("wrong", "192.0.2.1").status, 401);
    }
    // Even the right one has to wait, but only from there. What a visitor
    // claims about his address comes first, the web server writes the last one.
    assert_eq!(site.try_password(PASSWORD, "192.0.2.1").status, 429);
    assert_eq!(site.try_password(PASSWORD, "192.0.2.9, 192.0.2.1").status, 429);
    assert_eq!(site.try_password(PASSWORD, "192.0.2.2").status, 303);
}

#[test]
fn the_logo_shows_before_signing_in() {
    let site = Site::start(|path| support::fill(&support::newest(path)));
    let page = site.send("GET", "/", &[], "").body;
    for (file, kind) in [("/icon.svg", "image/svg+xml"), ("/app-icon.png", "image/png")] {
        assert!(page.contains(&format!("=\"{file}\"")), "{file}");
        let answer = site.send("GET", file, &[], "");
        assert_eq!((answer.status, answer.header("content-type")), (200, Some(kind)));
    }
    assert!(site.send("GET", "/manifest.json", &[], "").body.contains("/app-icon.png"));
}

#[test]
fn the_documentation_and_the_guide_are_behind_the_password() {
    let site = Site::start(|path| support::fill(&support::newest(path)));
    let cookie = site.cookie();
    for (address, there) in [("/docs", ["id=\"commandes\"", "/kick"]), ("/guide", ["id=\"03-xmlrpc\"", "GetStatus"])] {
        let answer = site.send("GET", address, &[], "");
        assert_eq!((answer.status, answer.header("Location")), (303, Some("/")));
        assert!(!answer.body.contains(there[1]));
        assert!(site.page(&cookie, "/").contains(&format!("href=\"{address}\"")));
        let page = site.page(&cookie, address);
        assert!(there.iter().all(|t| page.contains(t)), "{address}");
        // The security policy of the site refuses a script or a style written in the page.
        let scripts = page.matches("<script").count();
        assert_eq!((scripts, page.matches("type=\"text/markdown\"").count(), page.contains("<style")), (2, 1, false));
        // The guide shows such a style in its examples, outside of a tag.
        let shown = page.split("<script id=\"source\"").next().unwrap();
        assert!(!shown.split('<').filter_map(|s| s.split('>').next()).any(|tag| tag.contains(" style=\"")));
    }
    assert!(site.page(&cookie, "/docs").contains("href=\"/guide\""));
    assert!(site.page(&cookie, "/guide").contains("href=\"/docs\""));
    for file in ["/docs.css", "/docs.js"] {
        assert_eq!(site.send("GET", file, &[], "").status, 200);
    }
}

#[test]
fn the_characters_are_those_ticked_in_the_game() {
    let site = Site::start(|path| {
        let db = support::newest(path);
        support::fill(&db);
        // Two servers may not have the same list.
        db.execute_batch(
            "INSERT INTO settings VALUES (1, 'characters', '「я'), (2, 'characters', '「シ'), (2, 'other', '★')",
        )
        .unwrap();
    });
    let answer = site.send("GET", "/characters", &[], "");
    assert_eq!((answer.status, answer.header("Location")), (303, Some("/")));
    let cookie = site.cookie();
    let page = site.page(&cookie, "/characters");
    assert_eq!(page.matches("<button type=\"button\" title=\"U+").count(), 3);
    for text in [">「<", ">я<", ">シ<"] {
        assert_eq!(page.matches(text).count(), 1, "{text}");
    }
    assert!(!page.contains(" style=\"") && !page.contains("<style") && page.matches("<script").count() == 1);
    assert!(site.page(&cookie, "/docs").contains("href=\"/characters\""));
    for file in ["/characters.css", "/characters.js"] {
        assert_eq!(site.send("GET", file, &[], "").status, 200);
    }
    // A Warden from before the settings.
    let old = Site::start(|path| drop(support::older(path, 5)));
    assert!(old.page(&old.cookie(), "/characters").contains("/chars"));
}

#[test]
fn signing_out_ends_the_session() {
    let site = Site::start(|path| support::fill(&support::newest(path)));
    let cookie = site.cookie();
    let page = site.page(&cookie, "/");
    let key = page.split("name=\"key\" value=\"").nth(1).unwrap().split('"').next().unwrap();
    let headers = [("Origin", "https://site"), ("Cookie", cookie.as_str())];
    assert_eq!(site.send("POST", "/sign-out", &headers, "key=other").status, 403);
    site.page(&cookie, "/");
    assert_eq!(site.send("POST", "/sign-out", &headers, &format!("key={key}")).status, 303);
    assert_eq!(site.send("GET", "/", &[("Cookie", &cookie)], "").status, 401);
}

#[test]
fn the_page_shows_what_happens() {
    let site = Site::start(|path| support::fill(&support::newest(path)));
    let cookie = site.cookie();
    let page = site.page(&cookie, "/");
    let servers = part(&page, "servers");
    for text in ["2 / 20", "5 / 40", "27 / 34", "Spectator", "Vertical Garden", "No news from Warden since"] {
        assert!(servers.contains(text), "{text}");
    }
    assert!(part(&page, "logs").contains("/kick tibor") && part(&page, "chat").contains("take it from the left"));
    assert!(!part(&page, "chat").contains("evening all"));

    let shown = |query: &str| site.page(&cookie, query);
    let failed = shown("/?failed=1");
    assert!(part(&failed, "logs").contains("Not allowed") && !part(&failed, "logs").contains("/cptms"));
    // Commands of admins and votes are commands too.
    let commands = shown("/?type=command");
    for (text, there) in [("/admin add 685681", true), ("/skip", true), ("Joined", false)] {
        assert_eq!(part(&commands, "logs").contains(text), there, "{text}");
    }
    let one = shown("/?player=LEO_77");
    assert!(part(&one, "logs").contains("/cptms") && !part(&one, "logs").contains("/skip"));
    assert!(part(&one, "chat").contains("supposed to be") && !part(&one, "chat").contains("take it from"));
    let server = shown("/?server=old_rpg");
    assert!(!part(&server, "logs").contains("/skip") && part(&server, "logs").contains("TMX replays unavailable"));
    // The key of a server has changed since this address was kept.
    let gone = shown("/?server=old_key&view=logs");
    assert!(part(&gone, "logs").contains("/skip") && !gone.contains("old_key"));
    // A nickname is found without its colours, and words are never SQL.
    assert!(part(&shown("/?q=OLD+hand&room=2"), "chat").contains("evening all"));
    assert!(part(&shown("/?q=%27%29+OR+1%3D1+--"), "logs").contains("Nothing found."));

    // The same page is not sent twice. Ages in minutes may change in between.
    let first = site.send("GET", "/?server=mini", &[("Cookie", &cookie)], "");
    let tag = first.header("etag").unwrap();
    let again = site.send("GET", "/?server=mini", &[("Cookie", &cookie), ("If-None-Match", tag)], "");
    assert!(again.status == 304 || again.header("etag") != Some(tag));
}

#[test]
fn the_track_leads_to_its_page() {
    let site = Site::start(|path| support::fill(&support::newest(path)));
    let servers = site.page(&site.cookie(), "/");
    // Only on the first server: what the second one has is about another track.
    let link = "href=\"http://tmrpg.com/maps?game=tmnf&amp;map=101\" target=\"_blank\"";
    assert_eq!(servers.matches(link).count(), 1);
    assert_eq!(servers.matches("tmrpg.com").count(), 1);
    assert!(servers.contains("The Long Ladder"));

    let site = Site::start(|path| {
        let db = support::newest(path);
        support::fill(&db);
        db.execute("UPDATE settings SET value = 'm1 javascript:alert(1)' WHERE name = 'track page'", []).unwrap();
    });
    assert!(!site.page(&site.cookie(), "/").contains("javascript:"));
}

#[test]
fn prizes_to_pay_by_hand_stand_out() {
    let site = Site::open(
        |path| {
            let db = support::newest(path);
            support::fill(&db);
            support::owe(&db);
        },
        true,
    );
    let (heard, asked) = channel();
    support::pretend(&site.dir.path().join("w.sock"), move |line| heard.send(line).unwrap());
    let cookie = site.cookie();
    let page = site.page(&cookie, "/");
    let prizes = part(&page, "prizes");
    assert_eq!(prizes.matches("coppers to ").count(), 2, "neither the paid one, nor the one being paid");
    for text in ["To pay by hand: ", "1500 coppers to ", "(maria.k)", "place 1 of the week of 28/12/2026 on Warden RPG"]
    {
        assert!(prizes.contains(text), "{text}: {prizes}");
    }
    assert!(prizes.contains("needs 1577 with the fees: 1458 missing."));
    assert!(prizes.contains("Perhaps not paid: ") && prizes.contains("(tibor)"));
    site.act(&cookie, "server=rpg&do=prize&what=20815-1");
    let said = asked.try_recv().unwrap();
    assert_eq!(said, serde_json::json!({ "server": "rpg", "by": "boss", "command": "prizes paid 20815 1" }));

    // Nothing to say, but the place is there for the page to fill.
    let site = Site::start(|path| support::fill(&support::newest(path)));
    assert!(!part(&site.page(&site.cookie(), "/"), "prizes").contains("coppers"));
}

#[test]
fn names_and_messages_stay_text() {
    let site = Site::start(|path| {
        let db = support::newest(path);
        support::fill(&db);
        let evil = "$f00<img src=x onerror=alert(1)>\"'";
        db.execute("UPDATE players SET nickname = ?1", [evil]).unwrap();
        db.execute("UPDATE live_players SET nickname = ?1", [evil]).unwrap();
        db.execute("UPDATE live_servers SET name = ?1", [evil]).unwrap();
        db.execute("UPDATE maps SET name = ?1, author = ?1", [evil]).unwrap();
        db.execute("UPDATE chat SET text = ?1, login = login || ?1", [evil]).unwrap();
        db.execute("UPDATE activity SET text = ?1, failure = ?1", [evil]).unwrap();
    });
    let cookie = site.cookie();
    let page = site.page(&cookie, "/?player=%22%3E%3Cimg+src%3Dx%3E&q=%22%3E%3Cimg+src%3Dx%3E");
    assert_eq!(page.matches("<img").count(), 1, "only the logo");
    let page = site.page(&cookie, "/");
    assert!(page.matches("<img").count() == 1 && page.contains("&lt;img"));
}

#[test]
fn each_server_has_its_chat() {
    let site = Site::start(|path| support::fill(&support::newest(path)));
    let cookie = site.cookie();
    let answer = site.send("GET", "/?view=chat&room=2", &[("Cookie", &cookie)], "");
    let chat = part(&answer.body, "chat");
    // The newest message comes last, and nothing is unread on the first visit.
    assert!(chat.find("evening all").unwrap() < chat.find("gg").unwrap());
    assert!(!chat.contains("take it from the left") && !chat.contains("unread"));
    // The last choice is kept, also without it in the address.
    let room = answer.header("set-cookie").unwrap().split(';').next().unwrap().to_owned();
    assert_eq!(room, "__Host-room=2");
    let page = site.page(&format!("{cookie}; {room}; seen=1.4_2.9999_x"), "/?view=chat");
    assert!(part(&page, "chat").contains("evening all"));
    // Four are older in the first chat than this one.
    let first = page.split("data-room=\"1\"").nth(1).unwrap().split("</a>").next().unwrap();
    let count = first.split("class=\"unread\">").nth(1).unwrap().split('<').next().unwrap();
    assert_eq!(count, "9");
    assert!(site.page(&format!("{cookie}; __Host-room=99"), "/").contains("take it from the left"));
}

#[test]
fn older_lines_are_one_click_away() {
    let site = Site::start(|path| {
        let db = support::newest(path);
        support::fill(&db);
        for i in 0..250 {
            db.execute(
                "INSERT INTO activity(server_id, at, kind, login, text, failure) VALUES (1, 100, 'admin', '', ?1, '')",
                [format!("event {i}.")],
            )
            .unwrap();
        }
    });
    let cookie = site.cookie();
    let mut address = "/?server=old_rpg&type=admin".to_owned();
    let mut seen = 0;
    loop {
        let page = site.page(&cookie, &address);
        let logs = part(&page, "logs");
        seen += logs.matches("event ").count();
        let Some(next) = logs.split("<a href=\"").find(|a| a.contains(">Older<")) else { break };
        address = next.split('"').next().unwrap().replace("&amp;", "&");
    }
    assert_eq!(seen, 250);
}

/// The databases from before Warden kept the chat and the live state.
#[test]
fn an_older_warden_is_enough() {
    let site = Site::start(|path| {
        support::older(path, 13).execute_batch("INSERT INTO servers(key) VALUES ('rpg'); INSERT INTO activity VALUES (1, 1, 5, 'admin', 'a', '/kick b', '')").unwrap();
    });
    let page = site.page(&site.cookie(), "/");
    assert!(
        page.contains("/kick b")
            && page.contains("does not keep the chat")
            && page.contains("does not tell who is online")
    );
}

#[test]
fn the_database_is_only_read() {
    let site = Site::start(|path| support::fill(&support::newest(path)));
    let cookie = site.cookie();
    let files = || {
        let mut names: Vec<_> = std::fs::read_dir(site.dir.path()).unwrap().map(|f| f.unwrap().file_name()).collect();
        names.sort();
        names
    };
    // Warden is stopped: nothing appears beside its database.
    let before = (std::fs::read(site.database()).unwrap(), files());
    site.page(&cookie, "/");
    assert!((std::fs::read(site.database()).unwrap(), files()) == before);
    // Warden runs: its latest changes show, and it is never blocked.
    let warden = rusqlite::Connection::open(site.database()).unwrap();
    warden.execute("UPDATE activity SET text = 'just now' WHERE id = 30", []).unwrap();
    assert!(site.page(&cookie, "/").contains("just now"));
    warden.execute_batch("BEGIN IMMEDIATE; UPDATE activity SET text = 'not yet'").unwrap();
    assert!(!site.page(&cookie, "/").contains("not yet"));
    warden.execute_batch("COMMIT").unwrap();
    drop(warden);
    std::fs::remove_file(site.database()).unwrap();
    assert_eq!(site.send("GET", "/", &[("Cookie", &cookie)], "").status, 503);
}

#[test]
fn secrets_are_for_this_user_only() {
    let site = Site::start(|path| support::fill(&support::newest(path)));
    site.cookie();
    let mode = |name: &str| std::fs::metadata(site.dir.path().join(name)).unwrap().permissions().mode() & 0o777;
    assert_eq!([mode("data"), mode("data/password"), mode("data/sessions.json")], [0o700, 0o600, 0o600]);
}

#[test]
fn without_warden_the_page_only_shows() {
    let site = Site::start(|path| support::fill(&support::newest(path)));
    let cookie = site.cookie();
    for path in ["/", "/?view=tracks", "/?view=players&player=leo_77"] {
        let page = site.page(&cookie, path);
        assert!(
            !page.contains("action=\"/do\"") && !page.contains("view=tracks") && page.contains("<section id=\"logs\"")
        );
    }
    assert_eq!(site.act(&cookie, "do=next&server=rpg").status, 404);
}

#[test]
fn an_action_goes_to_warden_and_its_answer_shows() {
    let (site, asked) = Site::acting();
    let cookie = site.cookie();
    let answer = site.act(
        &cookie,
        "back=view%3Dtracks%26room%3D2&server=rpg&do=add&what=https%3A%2F%2Ftmnf.exchange%2Ftrackshow%2F12",
    );
    assert_eq!(answer.status, 303);
    let said = asked.try_recv().unwrap();
    assert_eq!(said, serde_json::json!({ "server": "rpg", "by": "boss", "command": "add 12" }));
    let address = answer.header("location").unwrap();
    assert!(address.starts_with("/?view=tracks&room=2&note="), "{address}");
    let page = site.page(&cookie, address);
    let note = part(&page, "note");
    assert!(note.contains("not on tmrpg.com?") && note.contains("name=\"text\" value=\"add 12 confirm\""));
    // Without the number of the answer, it is gone.
    assert!(!site.page(&cookie, "/?view=tracks&room=2").contains("id=\"note\""));
    site.act(&cookie, "server=rpg&do=run&text=add+12+confirm");
    assert_eq!(asked.try_recv().unwrap()["command"], "add 12 confirm");

    let refused = site.act(&cookie, "server=rpg&do=kick&what=old_hand&text=rude");
    let page = site.page(&cookie, refused.header("location").unwrap());
    assert!(page.contains("<section class=\"bad\" id=\"note\"") || page.contains("class=\"bad\""));
    assert!(page.contains("Old Hand is a Moderator!"));
    assert_eq!(asked.try_recv().unwrap()["command"], "kick old_hand rude");
}

#[test]
fn only_the_forms_of_the_page_do_something() {
    let (site, asked) = Site::acting();
    let cookie = site.cookie();
    let page = site.page(&cookie, "/");
    let key = page.split("name=\"key\" value=\"").nth(1).unwrap().split('"').next().unwrap();
    let good = format!("key={key}&server=rpg&do=next");
    let send = |headers: &[(&str, &str)], body: &str| site.send("POST", "/do", headers, body).status;
    let ours = ("Origin", "https://site");
    assert_eq!(send(&[ours, ("Cookie", "__Host-session=guess")], &good), 303);
    assert_eq!(send(&[ours], &good), 303);
    assert_eq!(send(&[("Cookie", &cookie)], &good), 403);
    assert_eq!(send(&[("Origin", "https://elsewhere"), ("Cookie", &cookie)], &good), 403);
    assert_eq!(send(&[ours, ("Cookie", &cookie)], "key=other&server=rpg&do=next"), 403);
    assert_eq!(site.send("GET", &format!("/do?{good}"), &[("Cookie", &cookie)], "").status, 405);
    // Neither another command nor two in one, and never a way to another site.
    for form in ["do=password&what=x", "do=kick&what=bob%0Anext", "do=kick&what=bob+rude", "do=say&text=+", "do="] {
        site.act(&cookie, &format!("server=rpg&{form}"));
    }
    assert!(asked.try_recv().is_err());
    let answer = site.act(&cookie, "server=rpg&do=next&back=%0D%0ASet-Cookie:a%3Db//evil.example");
    assert!(answer.header("location").unwrap().starts_with("/?Set-Cookiea=bevil.example&note="));
    assert_eq!(asked.try_recv().unwrap()["command"], "next confirm");
}

#[test]
fn each_server_has_buttons_and_a_command_line() {
    let (site, asked) = Site::acting();
    let cookie = site.cookie();
    let page = site.page(&cookie, "/");
    let servers = part(&page, "servers");
    assert!(servers.contains("25 min left"));
    assert_eq!(servers.matches(" left</span>").count(), 1, "the other end is of another track");
    // The third server is down.
    for text in ["value=\"extend\"", "value=\"restart\"", "placeholder=\"/command\"", "class=\"answers\""] {
        assert_eq!(servers.matches(text).count(), 2, "{text}");
    }
    let run = |form: &str| {
        let answer = site.act(&cookie, &format!("server=rpg&{form}"));
        let page = site.page(&cookie, answer.header("location").unwrap());
        (asked.try_recv().ok().map(|a| a["command"].as_str().unwrap().to_owned()), part(&page, "note").to_owned())
    };
    let (command, note) = run("do=extend");
    assert!(command.as_deref() == Some("extend") && note.contains("extend."));
    assert_eq!(run("do=timeleft&text=1h30").0.as_deref(), Some("timeleft 1h30"));
    assert_eq!(run("do=restart").0.as_deref(), Some("restart confirm"));
    let (command, note) = run("do=run&text=%2Flist+rpg%0A");
    assert!(command.as_deref() == Some("/list rpg") && note.contains("Rusted Sky"));
    assert!(run("do=run&text=%2Fskip").1.contains("value=\"skip confirm\""));
    assert!(run("do=run&text=%2Fstats").1.contains("only works in the game"));
    assert_eq!(site.act(&cookie, "server=rpg&do=run&text=++").status, 303);
    assert!(asked.try_recv().is_err());
}

#[test]
fn a_warden_that_is_gone_is_told() {
    let site = Site::open(|path| support::fill(&support::newest(path)), true);
    let cookie = site.cookie();
    let answer = site.act(&cookie, "server=rpg&do=next");
    assert!(site.page(&cookie, answer.header("location").unwrap()).contains("Warden does not answer."));
}

#[test]
fn tracks_and_players_are_found() {
    let (site, _asked) = Site::acting();
    let cookie = site.cookie();
    let tracks = |query: &str| part(&site.page(&cookie, &format!("/?view=tracks&{query}")), "tracks").to_owned();
    let all = tracks("room=1");
    for text in ["18 tracks", "Now playing", "In the queue", "Windmill"] {
        assert!(all.contains(text), "{text}");
    }
    let some = tracks("room=1&find=redwood+OLD_hand");
    assert!(some.contains("1 track<") && !some.contains("Windmill"));
    // Nothing can be done on a server that is down.
    let down = tracks("room=3");
    assert!(down.contains("1 track<") && !down.contains("value=\"remove\"") && down.contains("offline"));

    let players = |query: &str| part(&site.page(&cookie, &format!("/?view=players&{query}")), "players").to_owned();
    let all = players("");
    assert!(all.contains("being rude") && all.contains("Forever, by old_hand") && all.contains("By boss"));
    let there = players("player=LEO_77");
    for text in ["On old_rpg", "value=\"kick\"", "value=\"ban\"", "Remove friend", "18452 (rank 12)"] {
        assert!(there.contains(text), "{text}");
    }
    let away = players("player=guest_19");
    assert!(away.contains("Lift the ban") && !away.contains("value=\"kick\"") && !away.contains("value=\"mute\""));
    assert!(players("player=boss").contains("This is you.") && !players("player=boss").contains("value=\"ban\""));
    assert!(players("player=nobody").contains("no player with this login"));
}
