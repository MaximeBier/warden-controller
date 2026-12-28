//! The whole program over HTTP, with a database made by the files of Warden.

mod support;

use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    os::unix::fs::PermissionsExt,
    path::PathBuf,
};
use tempfile::TempDir;
use warden_dashboard::{auth::Auth, config::Config, web};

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
        let dir = tempfile::tempdir().unwrap();
        fill(&dir.path().join("w.db"));
        let config = Config {
            database: dir.path().join("w.db"),
            data: dir.path().join("data"),
            listen: ([127, 0, 0, 1], 0).into(),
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
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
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
    let site = Site::start(|path| support::fill(&support::with_live(path)));
    for path in ["/", "/?view=logs", "/?player=boss"] {
        let answer = site.send("GET", path, &[("Cookie", "__Host-session=guess")], "");
        assert_eq!(answer.status, 401);
        assert!(!answer.body.contains("Leo") && !answer.body.contains("faw"));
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
fn signing_out_ends_the_session() {
    let site = Site::start(|path| support::fill(&support::with_live(path)));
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
    let site = Site::start(|path| support::fill(&support::with_live(path)));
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
    let server = shown("/?server=faw_rpg");
    assert!(!part(&server, "logs").contains("/skip") && part(&server, "logs").contains("TMX replays unavailable"));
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
fn names_and_messages_stay_text() {
    let site = Site::start(|path| {
        let db = support::with_live(path);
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
    assert!(!page.contains("<img"));
    let page = site.page(&cookie, "/");
    assert!(!page.contains("<img") && page.contains("&lt;img"));
}

#[test]
fn each_server_has_its_chat() {
    let site = Site::start(|path| support::fill(&support::with_live(path)));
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
        let db = support::with_live(path);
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
    let mut address = "/?server=faw_rpg&type=admin".to_owned();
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

/// The databases of today, before Warden keeps the chat and the live state.
#[test]
fn an_older_warden_is_enough() {
    let site = Site::start(|path| {
        support::empty(path).execute_batch("INSERT INTO servers(key) VALUES ('rpg'); INSERT INTO activity VALUES (1, 1, 5, 'admin', 'a', '/kick b', '')").unwrap();
    });
    let page = site.page(&site.cookie(), "/");
    assert!(
        page.contains("/kick b")
            && page.contains("does not keep the chat")
            && page.contains("does not tell who is there")
    );
}

#[test]
fn the_database_is_only_read() {
    let site = Site::start(|path| support::fill(&support::with_live(path)));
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
    let site = Site::start(|path| support::fill(&support::with_live(path)));
    site.cookie();
    let mode = |name: &str| std::fs::metadata(site.dir.path().join(name)).unwrap().permissions().mode() & 0o777;
    assert_eq!([mode("data"), mode("data/password"), mode("data/sessions.json")], [0o700, 0o600, 0o600]);
}
