//! A database made with the real files of Warden, and invented players.

use rusqlite::{Connection, params};
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixListener,
    path::Path,
};

/// With the upgrades of Warden up to this version.
pub fn older(path: &Path, version: usize) -> Connection {
    let store = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/store");
    let db = Connection::open(path).unwrap();
    db.pragma_update(None, "journal_mode", "WAL").unwrap();
    let upgrades = (2..=version).map(|n| store.join(format!("upgrade-{n}.sql"))).take_while(|f| f.exists());
    for file in std::iter::once(store.join("schema.sql")).chain(upgrades) {
        db.execute_batch(&std::fs::read_to_string(file).unwrap()).unwrap();
    }
    db
}

pub fn newest(path: &Path) -> Connection {
    older(path, usize::MAX)
}

type Event = (i64, i64, &'static str, &'static str, &'static str, &'static str);

/// Three servers on an ordinary evening. The last one is down.
pub fn fill(db: &Connection) {
    let now: i64 = db.query_row("SELECT unixepoch()", [], |r| r.get(0)).unwrap();
    db.execute_batch("INSERT INTO servers(key) VALUES ('old_rpg'), ('rpg'), ('mini')").unwrap();
    for (login, nick) in [
        ("boss", "$o$fffBoss"),
        ("leo_77", "$0cfLeo"),
        ("maria.k", "$f80Ma$fffria"),
        ("tibor", "$s$f00т$f30ι$f60в$f90σ$fc0я"),
        ("nokturn", "$00fNok$i$66ftürn"),
        ("pixel.fox", "$fffpixel$f60.$ffffox"),
        ("suzuki_r", "鈴木$f00Я"),
        ("old_hand", "$888«$fffOld Hand$888»"),
    ] {
        db.execute("INSERT INTO players(login, nickname) VALUES (?1, ?2)", params![login, nick]).unwrap();
    }
    for (uid, name, author, checkpoints) in [
        ("m1", "$08fGlass $fffCathedral", "tibor", 34),
        ("m2", "$3b3The Long Ladder", "old_hand", 21),
        ("m3", "$f90Ember$fff Works II", "nokturn", 12),
        ("m4", "$fffMini$f0f#$fff041 Teapot", "pixel.fox", 7),
        ("m5", "$cf0Vertical Garden", "maria.k", 27),
        ("m6", "$fffRusted Sky", "leo_77", 18),
    ] {
        db.execute(
            "INSERT INTO maps(uid, name, author, checkpoints) VALUES (?1, ?2, ?3, ?4)",
            params![uid, name, author, checkpoints],
        )
        .unwrap();
    }
    for (server, name, uid, since, updated, max) in [
        (1, "$fffold$f80_rpg", "m1", 4320, 5, 20),
        (2, "$fffWarden $08fRPG", "m2", 11_400, 12, 40),
        (3, "$fffWarden $08fRPG $fffMini", "m4", 900, 2700, 40),
    ] {
        db.execute(
            "INSERT INTO live_servers VALUES (?1, ?2, 1, ?3, ?4, ?5, ?6)",
            params![server, name, uid, now - since, max, now - updated],
        )
        .unwrap();
    }
    for (server, uid, login, here, spectator, checkpoint) in [
        (1, "m1", "boss", 4900, 0, 12),
        (1, "m1", "leo_77", 3100, 0, 27),
        (2, "m2", "maria.k", 9600, 0, 19),
        (2, "m2", "tibor", 7300, 0, 8),
        (2, "m2", "nokturn", 2500, 0, 3),
        (2, "m2", "suzuki_r", 1300, 0, 0),
        (2, "m2", "old_hand", 12_800, 1, 0),
    ] {
        let nick = "SELECT nickname FROM players WHERE login = ?2";
        db.execute(
            &format!("INSERT INTO live_players VALUES (?1, ?2, ({nick}), ?3, ?4)"),
            params![server, login, now - here, spectator],
        )
        .unwrap();
        db.execute(
            "INSERT INTO live_runs VALUES (?1, ?2, ?3, zeroblob(?4))",
            params![server, login, uid, checkpoint * 4],
        )
        .unwrap();
    }
    db.execute(
        "INSERT INTO settings VALUES (1, 'track ends', (?1 + 1500) || ' m1'), (2, 'track ends', (?1 + 900) || ' m1')",
        [now],
    )
    .unwrap();
    // The second server has the page of a track it left.
    db.execute_batch(
        "INSERT INTO settings VALUES (1, 'track page', 'm1 http://tmrpg.com/maps?game=tmnf&map=101'),
             (2, 'track page', 'm1 http://tmrpg.com/maps?game=tmnf&map=101')",
    )
    .unwrap();
    for (server, position, uid, login) in [(1, 0, "m5", "leo_77"), (2, 0, "m3", "nokturn"), (2, 1, "m6", "maria.k")] {
        db.execute("INSERT INTO queue VALUES (?1, ?2, ?3, ?4)", params![server, position, uid, login]).unwrap();
    }

    // Where nobody is now, a few more tracks and players.
    for (i, name) in [
        "$fffHollow $08fPoint",
        "$f00Red$fffwood Descent",
        "$fffSnowfall $888Depot",
        "$0f0Moss $fffand Iron",
        "$fffThe $fc0Clockmaker",
        "$88fNight Shift",
        "$fffPaper $f80Boats",
        "$fffSaltline",
        "$f0fNeon $fffAttic",
        "$fffTwelve Bridges",
        "$8f8Quiet Machine",
        "$fffWindmill $f00#$fff7",
    ]
    .iter()
    .enumerate()
    {
        let author = ["tibor", "old_hand", "nokturn", "maria.k"][i % 4];
        db.execute(
            "INSERT INTO maps(uid, name, author, checkpoints) VALUES (?1, ?2, ?3, 20)",
            params![format!("n{i}"), name, author],
        )
        .unwrap();
    }
    db.execute_batch(
        "INSERT INTO server_maps SELECT s.id, m.uid FROM servers s, maps m WHERE s.id < 3 OR m.uid = 'm4';
         INSERT INTO players(login, nickname) VALUES ('guest_19', 'guest_19'), ('rammer', '$f00RAMMER'), ('lena_m', '$fcfLéna');
         INSERT INTO ranks VALUES ('old_hand', 2, 'boss', 0), ('maria.k', 1, 'boss', 0), ('leo_77', 1, 'boss', 0);",
    )
    .unwrap();
    db.execute("UPDATE players SET first_seen = ?1 - 8000000 + id * 500000, last_seen = ?1 - id * id * 4000", [now])
        .unwrap();
    db.execute("INSERT INTO bans VALUES ('guest_19', ?1 + 500000, 'being rude', 'boss', ?1 - 90000), ('rammer', NULL, '', 'old_hand', ?1 - 900000)", [now]).unwrap();
    // Not in the oldest bases.
    let _ = db.execute(
        "INSERT INTO site_ranking (game, place, login, nickname, points, average, finished) VALUES ('tmnf', 12, 'leo_77', 'leo_77', 18452, 9.4, 214), ('tmnf', 3, 'boss', 'boss', 40120, 3.1, 390)",
        [],
    );
    db.execute("INSERT INTO mutes VALUES ('pixel.fox', 'boss', ?1 - 1800)", [now]).unwrap();

    let evening: &[Event] = &[
        (2, 40, "command", "maria.k", "/compare with rpg tibor", ""),
        (1, 95, "command", "leo_77", "/cptms", ""),
        (2, 130, "command", "suzuki_r", "/kick tibor", "Not allowed"),
        (2, 210, "command", "nokturn", "/juke Ember Works II", ""),
        (1, 340, "admin", "boss", "/admin add 685681", ""),
        (0, 372, "warden", "", "TMX replays unavailable: the site did not answer in time", "Warning"),
        (2, 455, "vote", "", "Vote to skip failed, 2/3", ""),
        (2, 490, "vote", "tibor", "No", ""),
        (2, 502, "vote", "maria.k", "Yes", ""),
        (2, 515, "vote", "nokturn", "/skip", ""),
        (1, 610, "command", "leo_77", "/juke Vertical Garden", ""),
        (2, 700, "command", "old_hand", "/pm maria.k", ""),
        (2, 1300, "player", "suzuki_r", "Joined", ""),
        (1, 1420, "command", "leo_77", "/secrecs 14", ""),
        (2, 1610, "command", "tibor", "/c 1", ""),
        (2, 1800, "admin", "boss", "/mute pixel.fox", ""),
        (2, 1835, "player", "pixel.fox", "Left after 48min", ""),
        (2, 2500, "player", "nokturn", "Joined", ""),
        (3, 2710, "warden", "", "The game server closed the connection", "Error"),
        (3, 2900, "command", "pixel.fox", "/list author:pixel.fox", ""),
        (1, 3100, "player", "leo_77", "Joined", ""),
        (3, 3600, "track", "", "Mini#041 Teapot started (chosen by pixel.fox)", ""),
        (1, 4320, "track", "", "Glass Cathedral started (vote of leo_77, chosen by boss)", ""),
        (1, 4390, "command", "boss", "/next", ""),
        (1, 4900, "player", "boss", "Joined", ""),
        (2, 5200, "command", "maria.k", "/stats", ""),
        (2, 6100, "admin", "boss", "/admin kick guest_19 being rude", "Player not found"),
        (2, 7300, "player", "tibor", "Joined", ""),
        (2, 9600, "player", "maria.k", "Joined", ""),
        (2, 11_400, "track", "", "The Long Ladder started (chosen by old_hand)", ""),
    ];
    for (server, ago, kind, login, text, failure) in evening.iter().rev() {
        db.execute(
            "INSERT INTO activity(server_id, at, kind, login, text, failure) VALUES (nullif(?1, 0), ?2, ?3, ?4, ?5, ?6)",
            params![server, now - ago, kind, login, text, failure],
        )
        .unwrap();
    }
    for (server, ago, login, text) in [
        (3, 3900, "pixel.fox", "new teapot version is up"),
        (3, 3700, "pixel.fox", "the jump is easier now"),
        (3, 2950, "pixel.fox", "lag?"),
        (2, 12_100, "old_hand", "evening all"),
        (2, 9500, "maria.k", "hi! long ladder again? :D"),
        (2, 9470, "old_hand", "until somebody finishes it"),
        (2, 7250, "tibor", "$f90salut"),
        (1, 4800, "boss", "one run then I add the new one"),
        (1, 3050, "leo_77", "hey, is cp 14 supposed to be that tight?"),
        (1, 3020, "boss", "yes, take it from the left"),
        (2, 2450, "nokturn", "which sector do you lose the most on"),
        (2, 2400, "maria.k", "the pipe after cp 11, every time"),
        (1, 1500, "leo_77", "$ibetter from the left, thanks"),
        (2, 1250, "suzuki_r", "こんばんは"),
        (2, 480, "tibor", "no skip please, I am at cp 18"),
        (2, 440, "nokturn", "ok ok"),
        (1, 1450, "boss", "np"),
        (1, 900, "leo_77", "cp 27 with 40 s ahead of my best :o"),
        (1, 860, "boss", "$f80go go go"),
        (1, 330, "boss", "added, it is in /list"),
        (1, 300, "leo_77", "$ocool$z, after this run"),
        (2, 60, "maria.k", "19!! $s$ff0finally"),
        (2, 22, "old_hand", "gg"),
    ] {
        db.execute(
            "INSERT INTO chat(server_id, at, login, text) VALUES (?1, ?2, ?3, ?4)",
            params![server, now - ago, login, text],
        )
        .unwrap();
    }
}

/// Two prizes of the week that Warden left to its owner, one that it is paying
/// and one that is paid.
pub fn owe(db: &Connection) {
    db.execute_batch(
        "INSERT INTO weekly_places SELECT 2, 20815, 1, id, 612340, 1500, 'failed' FROM players WHERE login = 'maria.k';
         INSERT INTO weekly_places SELECT 2, 20815, 2, id, 618900, 500, 'sent' FROM players WHERE login = 'tibor';
         INSERT INTO weekly_places SELECT 2, 20822, 1, id, 600000, 1500, 'sent' FROM players WHERE login = 'leo_77';
         INSERT INTO weekly_places SELECT 2, 20808, 1, id, 600000, 1500, 'paid' FROM players WHERE login = 'nokturn';
         INSERT INTO settings VALUES
             (2, 'prize 20815 1', 'the server has 119 coppers and needs 1577 with the fees: 1458 missing'),
             (2, 'prize 20815 2', 'no clear answer of the game: no answer after 5 minutes');",
    )
    .unwrap();
}

/// Answers on the socket in place of Warden, and hands over what was asked.
pub fn pretend(socket: &Path, mut heard: impl FnMut(serde_json::Value) + Send + 'static) {
    let listener = UnixListener::bind(socket).unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let asked: serde_json::Value = serde_json::from_str(&line).unwrap();
            let command = asked["command"].as_str().unwrap().to_owned();
            heard(asked);
            let done = |text: &str| serde_json::json!({ "ok": true, "text": [text] });
            let answer = match command.split(' ').collect::<Vec<_>>()[..] {
                ["add", id] => {
                    let question = format!("Track {id} is not on tmrpg.com");
                    serde_json::json!({ "confirm": { "question": question, "yes": "Add", "command": format!("add {id} confirm") } })
                }
                ["remove", _] => serde_json::json!({ "confirm": {
                    "question": "Remove Redwood Descent from the server", "warning": "This track is on tmrpg.com!", "yes": "Remove", "command": "remove uid:n1 confirm" } }),
                ["/skip"] => serde_json::json!({ "confirm": {
                    "question": "Skip this track", "warning": "Everybody on the track will lose their run.", "yes": "Yes", "command": "skip confirm" } }),
                ["/stats"] => serde_json::json!({ "text": ["This command only works in the game!"] }),
                ["/list", ..] => {
                    serde_json::json!({ "ok": true, "text": ["Tracks: 2", "3  Ember Works II  nokturn", "6  Rusted Sky  leo_77"] })
                }
                ["add", ..] => done("MasterAdmin $fffBoss$z adds track: Night Harbour."),
                ["juke", ..] => done("Track was added to the jukebox by $fffBoss$z."),
                ["kick", "old_hand", ..] => serde_json::json!({ "text": ["Old Hand is a Moderator!"] }),
                ["say", ..] => serde_json::json!({ "ok": true }),
                [verb, who, ..] => done(&format!("MasterAdmin $fffBoss$z: {verb} {who}.")),
                _ => done(&format!("MasterAdmin $fffBoss$z: {command}.")),
            };
            writeln!(stream, "{answer}").unwrap();
        }
    });
}
