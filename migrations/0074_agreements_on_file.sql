CREATE TABLE agreements_on_file (
    case_id          TEXT PRIMARY KEY REFERENCES cases(id) ON DELETE CASCADE,
    method           TEXT NOT NULL CHECK (method IN ('uploaded', 'existing_file')),
    item_id          TEXT NOT NULL,
    relative_path    TEXT NOT NULL,
    file_name        TEXT NOT NULL,
    recorded_by      TEXT REFERENCES users(id) ON DELETE SET NULL,
    recorded_by_name TEXT NOT NULL,
    recorded_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
