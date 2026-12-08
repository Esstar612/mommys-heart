CREATE TABLE signup_referrals (
    user_id     TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    case_id     TEXT REFERENCES cases(id) ON DELETE SET NULL,
    heard_about TEXT NOT NULL DEFAULT '',
    detail      TEXT NOT NULL DEFAULT '',
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
