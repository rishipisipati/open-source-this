CREATE TABLE IF NOT EXISTS workspaces (
  id          TEXT PRIMARY KEY,
  version     INTEGER NOT NULL,
  doc         TEXT NOT NULL,
  updated_at  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS publications (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  workspace_id  TEXT NOT NULL REFERENCES workspaces(id),
  published_at  TEXT NOT NULL,
  doc           TEXT NOT NULL,
  shift_count   INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS publications_by_workspace ON publications(workspace_id, id DESC);
