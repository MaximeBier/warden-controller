-- Another account of the same player, and their main one. Nothing moves: each time, rank and
-- setting stays with its own account.
CREATE TABLE accounts (
    login     TEXT PRIMARY KEY,
    main      TEXT NOT NULL,
    linked_by TEXT NOT NULL,
    linked_at INTEGER NOT NULL
) WITHOUT ROWID;
CREATE INDEX accounts_by_main ON accounts(main);
-- Every two accounts of the same player.
CREATE VIEW same_player(player_id, other_id) AS
    WITH known(id, main) AS (
        SELECT p.id, a.main FROM accounts a JOIN players p ON p.login = a.login
        UNION SELECT p.id, a.main FROM accounts a JOIN players p ON p.login = a.main
    )
    SELECT x.id, y.id FROM known x JOIN known y ON y.main = x.main AND y.id <> x.id;
-- The records with one line for each player, whatever the account.
CREATE VIEW best_records AS
    SELECT r.* FROM records r WHERE NOT EXISTS (
        SELECT 1 FROM same_player s JOIN records o ON o.map_id = r.map_id AND o.player_id = s.other_id
        WHERE s.player_id = r.player_id AND (o.time, o.set_at, o.player_id) < (r.time, r.set_at, r.player_id)
    );
