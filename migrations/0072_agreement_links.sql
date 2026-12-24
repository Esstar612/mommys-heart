ALTER TABLE client_agreements DROP CONSTRAINT client_agreements_pkey;
ALTER TABLE client_agreements ADD COLUMN id BIGSERIAL PRIMARY KEY;
ALTER TABLE client_agreements ALTER COLUMN user_id DROP NOT NULL;
ALTER TABLE client_agreements ADD COLUMN contact_id TEXT REFERENCES contacts(id) ON DELETE SET NULL;
CREATE INDEX client_agreements_user_idx ON client_agreements (user_id);

CREATE TABLE agreement_links (
    token_hash TEXT PRIMARY KEY,
    case_id    TEXT NOT NULL REFERENCES cases(id) ON DELETE CASCADE,
    contact_id TEXT REFERENCES contacts(id) ON DELETE SET NULL,
    created_by TEXT REFERENCES users(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at TIMESTAMPTZ NOT NULL,
    used_at    TIMESTAMPTZ,
    emailed_to TEXT,
    opened_at  TIMESTAMPTZ
);

CREATE INDEX agreement_links_case_idx ON agreement_links (case_id);
