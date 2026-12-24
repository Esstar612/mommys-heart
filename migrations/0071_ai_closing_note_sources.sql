ALTER TABLE ai_source_records
    DROP CONSTRAINT ai_source_records_kind_check,
    ADD CONSTRAINT ai_source_records_kind_check CHECK (kind IN (
        'note', 'legacy_note', 'case_info', 'people', 'status_history', 'task', 'intake',
        'legal_memo', 'closing_note'
    ));

ALTER TABLE ai_case_summaries ADD COLUMN read_closing_notes BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE ai_case_summaries ALTER COLUMN read_closing_notes SET DEFAULT true;
ALTER TABLE ai_action_plans ADD COLUMN read_closing_notes BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE ai_action_plans ALTER COLUMN read_closing_notes SET DEFAULT true;
