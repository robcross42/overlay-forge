CREATE TABLE IF NOT EXISTS endeavour_access (
    owner TEXT NOT NULL REFERENCES browser_access(email),
    member TEXT NOT NULL REFERENCES browser_access(email),
    PRIMARY KEY(owner, member)
);
CREATE TABLE IF NOT EXISTS endeavour (
    id TEXT PRIMARY KEY NOT NULL,
    owner TEXT NOT NULL REFERENCES browser_access(email),
    title TEXT NOT NULL,
    shared INTEGER NOT NULL DEFAULT 0,
    archived INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS endeavour_item (
    id TEXT PRIMARY KEY NOT NULL,
    workspace TEXT NOT NULL REFERENCES endeavour(id),
    kind TEXT NOT NULL,
    title TEXT NOT NULL,
    planned TEXT NOT NULL,
    due TEXT NOT NULL,
    step TEXT NOT NULL,
    link TEXT NOT NULL,
    shared INTEGER NOT NULL DEFAULT 0,
    notes TEXT NOT NULL,
    status TEXT NOT NULL,
    completed INTEGER,
    snoozed INTEGER,
    revision INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX IF NOT EXISTS endeavour_item_workspace ON endeavour_item(workspace);
CREATE TABLE IF NOT EXISTS endeavour_message (
    id INTEGER PRIMARY KEY,
    workspace TEXT NOT NULL REFERENCES endeavour(id),
    author TEXT NOT NULL,
    body TEXT NOT NULL,
    sent INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS endeavour_thread ON endeavour_message(workspace, id);
