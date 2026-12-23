ALTER TABLE case_record_files DROP CONSTRAINT case_record_files_kind_check;
ALTER TABLE case_record_files ADD CONSTRAINT case_record_files_kind_check
    CHECK (kind IN ('legal_memo', 'closing_note', 'service_agreement'));
