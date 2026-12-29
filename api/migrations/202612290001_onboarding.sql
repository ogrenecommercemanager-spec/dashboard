-- A short-lived start ticket follows verified email, before a tenant exists.
CREATE TABLE verification_challenges (
    user_id uuid NOT NULL REFERENCES users(id),
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    created_at timestamptz NOT NULL DEFAULT now(),
    used_at timestamptz
);
CREATE INDEX challenge_rate ON verification_challenges(user_id,created_at);
ALTER TABLE verification_challenges ENABLE ROW LEVEL SECURITY;
ALTER TABLE verification_challenges FORCE ROW LEVEL SECURITY;
CREATE POLICY self_only ON verification_challenges USING (
    EXISTS (SELECT FROM users u WHERE u.id=user_id AND u.auth_provider=identity_provider()
      AND u.provider_subject=current_setting('app.subject',true) AND u.closed_at IS NULL)
);

CREATE TABLE onboarding_sessions (
    business_id uuid PRIMARY KEY REFERENCES businesses(id),
    challenge_id uuid UNIQUE NOT NULL REFERENCES verification_challenges(id),
    current_step text NOT NULL DEFAULT 'profile',
    version integer NOT NULL DEFAULT 1 CHECK(version>0),
    country text NOT NULL DEFAULT 'US' CHECK(country='US'),
    timezone text,
    reference text,
    last_error text,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE onboarding_step_events (
    business_id uuid REFERENCES onboarding_sessions(business_id),
    version integer NOT NULL,
    step text NOT NULL,
    request_id uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY(business_id,version)
);
ALTER TABLE onboarding_sessions ENABLE ROW LEVEL SECURITY;
ALTER TABLE onboarding_sessions FORCE ROW LEVEL SECURITY;
ALTER TABLE onboarding_step_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE onboarding_step_events FORCE ROW LEVEL SECURITY;
CREATE POLICY owner_only ON onboarding_sessions USING (staff_role(business_id,'{owner}'));
CREATE POLICY owner_only ON onboarding_step_events USING (staff_role(business_id,'{owner}'));
