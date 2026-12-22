CREATE TABLE ai_case_summaries (
    id              TEXT PRIMARY KEY,
    case_id         TEXT NOT NULL REFERENCES cases(id) ON DELETE RESTRICT,
    version_no      INTEGER,
    status          TEXT NOT NULL DEFAULT 'generating',
    trigger_kind    TEXT NOT NULL,
    started_by_id   TEXT REFERENCES users(id) ON DELETE RESTRICT,
    started_by_name TEXT NOT NULL,
    started_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    finished_at     TIMESTAMPTZ,
    error           TEXT NOT NULL DEFAULT '',
    prompt_version  TEXT NOT NULL,
    model           TEXT NOT NULL DEFAULT '',
    records_through TIMESTAMPTZ,
    source_count    INTEGER NOT NULL DEFAULT 0,
    uses_legal_memos BOOLEAN NOT NULL DEFAULT false,
    content         JSONB,
    review_status   TEXT NOT NULL DEFAULT 'not_reviewed',
    reviewed_by_id  TEXT REFERENCES users(id) ON DELETE RESTRICT,
    reviewed_by_name TEXT NOT NULL DEFAULT '',
    reviewed_at     TIMESTAMPTZ,
    review_reason   TEXT NOT NULL DEFAULT '',
    seq             BIGSERIAL,
    CONSTRAINT ai_case_summaries_status_check
        CHECK (status IN ('generating', 'ready', 'failed')),
    CONSTRAINT ai_case_summaries_trigger_check
        CHECK (trigger_kind IN ('manual', 'refresh')),
    CONSTRAINT ai_case_summaries_review_check
        CHECK (review_status IN ('not_reviewed', 'reviewed', 'reviewed_with_edits')),
    CONSTRAINT ai_case_summaries_ready_check
        CHECK ((status = 'ready') = (version_no IS NOT NULL AND content IS NOT NULL)),
    CONSTRAINT ai_case_summaries_content_check
        CHECK (content IS NULL OR jsonb_typeof(content) = 'object'),
    CONSTRAINT ai_case_summaries_review_ready_check
        CHECK (review_status = 'not_reviewed' OR status = 'ready'),
    CONSTRAINT ai_case_summaries_version_unique UNIQUE (case_id, version_no)
);

CREATE INDEX ai_case_summaries_case_idx ON ai_case_summaries (case_id, seq DESC);
CREATE UNIQUE INDEX ai_case_summaries_one_generating_idx
    ON ai_case_summaries (case_id) WHERE status = 'generating';

CREATE TABLE ai_summary_edits (
    id              TEXT PRIMARY KEY,
    summary_id      TEXT NOT NULL REFERENCES ai_case_summaries(id) ON DELETE RESTRICT,
    section         TEXT NOT NULL,
    removed         TEXT NOT NULL DEFAULT '',
    added           TEXT NOT NULL DEFAULT '',
    edited_by_id    TEXT NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    edited_by_name  TEXT NOT NULL,
    edited_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    seq             BIGSERIAL,
    CONSTRAINT ai_summary_edits_section_check CHECK (section IN (
        'needs_goals', 'background', 'current_status', 'done_so_far',
        'recent_developments', 'missing_conflicting', 'still_needed', 'professional_eye'
    )),
    CONSTRAINT ai_summary_edits_change_check CHECK (btrim(removed) <> '' OR btrim(added) <> '')
);

CREATE INDEX ai_summary_edits_summary_idx ON ai_summary_edits (summary_id, seq);

CREATE TABLE ai_action_plans (
    id              TEXT PRIMARY KEY,
    case_id         TEXT NOT NULL REFERENCES cases(id) ON DELETE RESTRICT,
    summary_id      TEXT NOT NULL REFERENCES ai_case_summaries(id) ON DELETE RESTRICT,
    version_no      INTEGER,
    status          TEXT NOT NULL DEFAULT 'generating',
    trigger_kind    TEXT NOT NULL,
    started_by_id   TEXT REFERENCES users(id) ON DELETE RESTRICT,
    started_by_name TEXT NOT NULL,
    started_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    finished_at     TIMESTAMPTZ,
    error           TEXT NOT NULL DEFAULT '',
    prompt_version  TEXT NOT NULL,
    model           TEXT NOT NULL DEFAULT '',
    records_through TIMESTAMPTZ,
    source_count    INTEGER NOT NULL DEFAULT 0,
    uses_legal_memos BOOLEAN NOT NULL DEFAULT false,
    seq             BIGSERIAL,
    CONSTRAINT ai_action_plans_status_check
        CHECK (status IN ('generating', 'ready', 'failed')),
    CONSTRAINT ai_action_plans_trigger_check
        CHECK (trigger_kind IN ('manual', 'refresh')),
    CONSTRAINT ai_action_plans_ready_check
        CHECK ((status = 'ready') = (version_no IS NOT NULL)),
    CONSTRAINT ai_action_plans_version_unique UNIQUE (case_id, version_no)
);

CREATE INDEX ai_action_plans_case_idx ON ai_action_plans (case_id, seq DESC);
CREATE UNIQUE INDEX ai_action_plans_one_generating_idx
    ON ai_action_plans (case_id) WHERE status = 'generating';

CREATE TABLE ai_plan_actions (
    id                     TEXT PRIMARY KEY,
    plan_id                TEXT NOT NULL REFERENCES ai_action_plans(id) ON DELETE RESTRICT,
    ord                    INTEGER NOT NULL,
    match_key              TEXT NOT NULL,
    title                  TEXT NOT NULL,
    client_need_quote      TEXT NOT NULL DEFAULT '',
    need_source            TEXT NOT NULL DEFAULT '',
    step                   TEXT NOT NULL DEFAULT '',
    why                    JSONB NOT NULL DEFAULT '[]'::jsonb,
    priority               TEXT NOT NULL,
    priority_reason        TEXT NOT NULL DEFAULT '',
    area                   TEXT NOT NULL,
    required_reviewer_role TEXT NOT NULL DEFAULT '',
    suggested_follow_up    TEXT NOT NULL DEFAULT '',
    deadline_note          TEXT NOT NULL DEFAULT '',
    clarify                JSONB NOT NULL DEFAULT '[]'::jsonb,
    documents              JSONB NOT NULL DEFAULT '[]'::jsonb,
    team_assignments       JSONB NOT NULL DEFAULT '[]'::jsonb,
    eligibility            JSONB NOT NULL DEFAULT '[]'::jsonb,
    eligibility_note       TEXT NOT NULL DEFAULT '',
    carried_from_action_id TEXT REFERENCES ai_plan_actions(id) ON DELETE RESTRICT,
    CONSTRAINT ai_plan_actions_title_check CHECK (btrim(title) <> ''),
    CONSTRAINT ai_plan_actions_priority_check CHECK (priority IN ('high', 'medium', 'low')),
    CONSTRAINT ai_plan_actions_area_check CHECK (area IN (
        'legal', 'social_services', 'mental_health', 'housing', 'benefits',
        'employment', 'immigration', 'other'
    )),
    CONSTRAINT ai_plan_actions_lists_check CHECK (
        jsonb_typeof(why) = 'array' AND jsonb_typeof(clarify) = 'array'
        AND jsonb_typeof(documents) = 'array' AND jsonb_typeof(team_assignments) = 'array'
        AND jsonb_typeof(eligibility) = 'array'
    ),
    CONSTRAINT ai_plan_actions_ord_unique UNIQUE (plan_id, ord)
);

CREATE INDEX ai_plan_actions_match_idx ON ai_plan_actions (match_key);

CREATE TABLE ai_plan_action_decisions (
    id                  TEXT PRIMARY KEY,
    action_id           TEXT NOT NULL UNIQUE REFERENCES ai_plan_actions(id) ON DELETE RESTRICT,
    decision            TEXT NOT NULL,
    reason              TEXT NOT NULL DEFAULT '',
    decided_by_id       TEXT NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    decided_by_name     TEXT NOT NULL,
    decided_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    edits               JSONB NOT NULL DEFAULT '[]'::jsonb,
    tasks               JSONB NOT NULL DEFAULT '[]'::jsonb,
    case_plan_action_id TEXT REFERENCES case_plan_actions(id) ON DELETE RESTRICT,
    carried_forward     BOOLEAN NOT NULL DEFAULT false,
    CONSTRAINT ai_plan_action_decisions_decision_check
        CHECK (decision IN ('approved', 'deferred', 'rejected')),
    CONSTRAINT ai_plan_action_decisions_reason_check
        CHECK (decision = 'approved' OR btrim(reason) <> ''),
    CONSTRAINT ai_plan_action_decisions_plan_action_check
        CHECK ((decision = 'approved') = (case_plan_action_id IS NOT NULL)),
    CONSTRAINT ai_plan_action_decisions_lists_check
        CHECK (jsonb_typeof(edits) = 'array' AND jsonb_typeof(tasks) = 'array')
);

CREATE TABLE ai_source_records (
    id            TEXT PRIMARY KEY,
    summary_id    TEXT REFERENCES ai_case_summaries(id) ON DELETE RESTRICT,
    plan_id       TEXT REFERENCES ai_action_plans(id) ON DELETE RESTRICT,
    ref           TEXT NOT NULL,
    kind          TEXT NOT NULL,
    record_id     TEXT NOT NULL DEFAULT '',
    label         TEXT NOT NULL,
    version_label TEXT NOT NULL DEFAULT '',
    as_of         TIMESTAMPTZ,
    seq           BIGSERIAL,
    CONSTRAINT ai_source_records_owner_check
        CHECK ((summary_id IS NULL) <> (plan_id IS NULL)),
    CONSTRAINT ai_source_records_kind_check CHECK (kind IN (
        'note', 'legacy_note', 'case_info', 'people', 'status_history', 'task', 'intake',
        'legal_memo'
    ))
);

CREATE UNIQUE INDEX ai_source_records_summary_ref_idx
    ON ai_source_records (summary_id, ref) WHERE summary_id IS NOT NULL;
CREATE UNIQUE INDEX ai_source_records_plan_ref_idx
    ON ai_source_records (plan_id, ref) WHERE plan_id IS NOT NULL;

CREATE FUNCTION prevent_ready_ai_summary_change() RETURNS trigger AS $$
DECLARE
    unreviewed ai_case_summaries%ROWTYPE;
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.status = 'ready' THEN
            RAISE EXCEPTION 'A generated AI case summary cannot be deleted.';
        END IF;
        RETURN OLD;
    END IF;
    IF OLD.status = 'ready' THEN
        unreviewed := NEW;
        unreviewed.review_status := OLD.review_status;
        unreviewed.reviewed_by_id := OLD.reviewed_by_id;
        unreviewed.reviewed_by_name := OLD.reviewed_by_name;
        unreviewed.reviewed_at := OLD.reviewed_at;
        unreviewed.review_reason := OLD.review_reason;
        IF ROW(unreviewed.*) IS DISTINCT FROM ROW(OLD.*) THEN
            RAISE EXCEPTION 'A generated AI case summary cannot be changed.';
        END IF;
        IF OLD.reviewed_at IS NOT NULL
           AND (NEW.review_status, NEW.reviewed_by_id, NEW.reviewed_by_name, NEW.reviewed_at,
                NEW.review_reason)
               IS DISTINCT FROM
               (OLD.review_status, OLD.reviewed_by_id, OLD.reviewed_by_name, OLD.reviewed_at,
                OLD.review_reason) THEN
            RAISE EXCEPTION 'A reviewed AI case summary cannot be reviewed again.';
        END IF;
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER ai_case_summaries_ready_immutable
    BEFORE UPDATE OR DELETE ON ai_case_summaries
    FOR EACH ROW EXECUTE FUNCTION prevent_ready_ai_summary_change();

CREATE FUNCTION prevent_ready_ai_plan_change() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.status = 'ready' THEN
            RAISE EXCEPTION 'A generated AI action plan cannot be deleted.';
        END IF;
        RETURN OLD;
    END IF;
    IF OLD.status = 'ready' AND ROW(NEW.*) IS DISTINCT FROM ROW(OLD.*) THEN
        RAISE EXCEPTION 'A generated AI action plan cannot be changed.';
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER ai_action_plans_ready_immutable
    BEFORE UPDATE OR DELETE ON ai_action_plans
    FOR EACH ROW EXECUTE FUNCTION prevent_ready_ai_plan_change();

CREATE FUNCTION prevent_ai_record_change() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'AI case records cannot be changed or deleted.';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER ai_plan_actions_no_update
    BEFORE UPDATE OR DELETE ON ai_plan_actions
    FOR EACH ROW EXECUTE FUNCTION prevent_ai_record_change();

CREATE TRIGGER ai_plan_action_decisions_no_update
    BEFORE UPDATE OR DELETE ON ai_plan_action_decisions
    FOR EACH ROW EXECUTE FUNCTION prevent_ai_record_change();

CREATE TRIGGER ai_summary_edits_no_update
    BEFORE UPDATE OR DELETE ON ai_summary_edits
    FOR EACH ROW EXECUTE FUNCTION prevent_ai_record_change();

CREATE TRIGGER ai_source_records_no_update
    BEFORE UPDATE OR DELETE ON ai_source_records
    FOR EACH ROW EXECUTE FUNCTION prevent_ai_record_change();

CREATE FUNCTION prevent_finished_ai_version_child() RETURNS trigger AS $$
BEGIN
    IF TG_TABLE_NAME = 'ai_plan_actions' THEN
        IF EXISTS (SELECT 1 FROM ai_action_plans WHERE id = NEW.plan_id AND status <> 'generating') THEN
            RAISE EXCEPTION 'A finished AI action plan cannot gain actions.';
        END IF;
    ELSIF EXISTS (SELECT 1 FROM ai_case_summaries WHERE id = NEW.summary_id AND status <> 'generating')
       OR EXISTS (SELECT 1 FROM ai_action_plans WHERE id = NEW.plan_id AND status <> 'generating') THEN
        RAISE EXCEPTION 'A finished AI version cannot gain source records.';
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER ai_plan_actions_parent_generating
    BEFORE INSERT ON ai_plan_actions
    FOR EACH ROW EXECUTE FUNCTION prevent_finished_ai_version_child();

CREATE TRIGGER ai_source_records_parent_generating
    BEFORE INSERT ON ai_source_records
    FOR EACH ROW EXECUTE FUNCTION prevent_finished_ai_version_child();

CREATE TABLE ai_usage (
    id            BIGSERIAL PRIMARY KEY,
    case_id       TEXT NOT NULL REFERENCES cases(id) ON DELETE RESTRICT,
    part          TEXT NOT NULL,
    model         TEXT NOT NULL DEFAULT '',
    input_tokens  BIGINT NOT NULL,
    output_tokens BIGINT NOT NULL,
    cost_usd      DOUBLE PRECISION NOT NULL,
    status        TEXT NOT NULL DEFAULT 'reserved',
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ai_usage_part_check CHECK (part IN ('summary', 'plan')),
    CONSTRAINT ai_usage_status_check CHECK (status IN ('reserved', 'reported', 'unreported')),
    CONSTRAINT ai_usage_tokens_check CHECK (input_tokens >= 0 AND output_tokens >= 0 AND cost_usd >= 0)
);

CREATE INDEX ai_usage_created_idx ON ai_usage (created_at);
