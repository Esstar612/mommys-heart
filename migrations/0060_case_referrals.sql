CREATE TABLE case_referrals (
    id                      TEXT PRIMARY KEY,
    case_id                 TEXT NOT NULL REFERENCES cases(id) ON DELETE RESTRICT,
    closing_note_id         TEXT REFERENCES closing_notes(id) ON DELETE RESTRICT,
    kind                    TEXT NOT NULL,
    organization_id         TEXT REFERENCES organizations(id) ON DELETE SET NULL,
    provider_name           TEXT NOT NULL,
    provider_detail         TEXT NOT NULL DEFAULT '',
    referred_on             DATE NOT NULL,
    how_told                TEXT NOT NULL,
    note                    TEXT NOT NULL DEFAULT '',
    client_consented        BOOLEAN,
    track                   BOOLEAN NOT NULL DEFAULT true,
    follow_up_on            DATE,
    follow_up_assignee_id   TEXT REFERENCES users(id) ON DELETE SET NULL,
    follow_up_assignee_name TEXT NOT NULL DEFAULT '',
    follow_up_task_id       TEXT REFERENCES case_tasks(id) ON DELETE SET NULL,
    tracking_started_on     DATE,
    status                  TEXT NOT NULL DEFAULT 'referral_made',
    status_note             TEXT NOT NULL DEFAULT '',
    status_updated_on       DATE,
    note_snapshot           JSONB,
    created_by_id           TEXT REFERENCES users(id) ON DELETE SET NULL,
    created_by_name         TEXT NOT NULL,
    created_at              TIMESTAMPTZ NOT NULL DEFAULT now(),
    seq                     BIGSERIAL,
    CONSTRAINT case_referrals_provider_check CHECK (btrim(provider_name) <> ''),
    CONSTRAINT case_referrals_kind_check CHECK (kind IN ('jurisdictional_referral', 'referred_elsewhere')),
    CONSTRAINT case_referrals_how_told_check CHECK (how_told IN ('phone_call', 'text', 'email', 'letter')),
    CONSTRAINT case_referrals_status_check CHECK (status IN (
        'referral_made', 'client_contacted_provider', 'connected', 'did_not_connect'
    )),
    CONSTRAINT case_referrals_follow_up_check CHECK (NOT track OR follow_up_on IS NOT NULL),
    CONSTRAINT case_referrals_tracking_check CHECK (
        (tracking_started_on IS NULL) = (closing_note_id IS NULL)
    ),
    CONSTRAINT case_referrals_snapshot_check CHECK (
        (closing_note_id IS NULL) = (note_snapshot IS NULL)
    )
);

CREATE INDEX case_referrals_case_idx ON case_referrals (case_id, seq);
CREATE INDEX case_referrals_note_idx ON case_referrals (closing_note_id) WHERE closing_note_id IS NOT NULL;
CREATE INDEX case_referrals_tracked_idx ON case_referrals (status_updated_on)
    WHERE tracking_started_on IS NOT NULL;
CREATE UNIQUE INDEX case_referrals_one_untracked_idx ON case_referrals (case_id)
    WHERE tracking_started_on IS NULL;

ALTER TABLE case_record_files DROP CONSTRAINT case_record_files_kind_check;
ALTER TABLE case_record_files ADD CONSTRAINT case_record_files_kind_check
    CHECK (kind IN ('legal_memo', 'closing_note'));
