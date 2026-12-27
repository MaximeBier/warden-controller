-- What happened on the servers, for `/logs`. Kept for `activity_days`.
-- Without a server, it is about Warden itself.
CREATE TABLE activity (
    id        INTEGER PRIMARY KEY,
    server_id INTEGER REFERENCES servers(id),
    at        INTEGER NOT NULL,
    kind      TEXT NOT NULL,
    login     TEXT NOT NULL,
    text      TEXT NOT NULL,
    -- Why it failed, empty otherwise.
    failure   TEXT NOT NULL
);
CREATE INDEX activity_at ON activity(at);
CREATE INDEX activity_login ON activity(login);
