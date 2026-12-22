ALTER TABLE cases ADD COLUMN documents_template_applied_at TIMESTAMPTZ;

CREATE TABLE client_uploads (
    id          TEXT PRIMARY KEY,
    case_id     TEXT NOT NULL REFERENCES cases(id) ON DELETE CASCADE,
    user_id     TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    category    TEXT NOT NULL,
    file_name   TEXT NOT NULL,
    size_bytes  BIGINT NOT NULL,
    uploaded_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX client_uploads_case_user_idx ON client_uploads (case_id, user_id, uploaded_at DESC);
