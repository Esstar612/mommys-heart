ALTER TABLE cases ADD COLUMN documents_template_applied_at TIMESTAMPTZ;
ALTER TABLE cases ADD COLUMN documents_sync_incomplete BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE case_document_permissions ADD COLUMN item_id TEXT;

CREATE TABLE client_uploads (
    id            TEXT PRIMARY KEY,
    case_id       TEXT NOT NULL REFERENCES cases(id) ON DELETE CASCADE,
    user_id       TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    category      TEXT NOT NULL,
    original_name TEXT NOT NULL,
    sha256        TEXT NOT NULL,
    file_name     TEXT NOT NULL DEFAULT '',
    size_bytes    BIGINT NOT NULL,
    uploaded_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    completed_at  TIMESTAMPTZ,
    UNIQUE (case_id, user_id, category, sha256)
);

CREATE INDEX client_uploads_case_user_idx ON client_uploads (case_id, user_id, uploaded_at DESC);
