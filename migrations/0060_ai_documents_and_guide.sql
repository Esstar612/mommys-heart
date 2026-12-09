-- The AI summary and plan can now cite uploaded case documents, and the plan can
-- cite the organization's next-steps guide.
ALTER TABLE ai_source_records DROP CONSTRAINT ai_source_records_kind_check;
ALTER TABLE ai_source_records ADD CONSTRAINT ai_source_records_kind_check CHECK (kind IN (
    'note', 'legacy_note', 'case_info', 'people', 'status_history', 'task', 'intake',
    'legal_memo', 'document', 'guide'
));

-- Common situations and their usual next steps, written and approved by the
-- organization's attorneys. Only approved, active entries reach the AI.
CREATE TABLE ai_guide_entries (
    id              TEXT PRIMARY KEY,
    situation       TEXT NOT NULL,
    next_steps      TEXT NOT NULL,
    jurisdiction    TEXT NOT NULL DEFAULT '',
    reference       TEXT NOT NULL DEFAULT '',
    approved_by     TEXT NOT NULL DEFAULT '',
    approved_on     DATE,
    -- Who entered the approval in the CRM; the attorney may not be a CRM user.
    approval_recorded_by TEXT NOT NULL DEFAULT '',
    archived        BOOLEAN NOT NULL DEFAULT false,
    updated_by_id   TEXT REFERENCES users(id) ON DELETE SET NULL,
    updated_by_name TEXT NOT NULL DEFAULT '',
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    seq             BIGSERIAL,
    CONSTRAINT ai_guide_entries_text_check
        CHECK (btrim(situation) <> '' AND btrim(next_steps) <> ''),
    CONSTRAINT ai_guide_entries_approval_check
        CHECK ((btrim(approved_by) = '') = (approved_on IS NULL))
);
