ALTER TABLE onboarding_sessions
 ADD COLUMN legal_confirmed boolean NOT NULL DEFAULT false,
 ADD COLUMN contact text NOT NULL DEFAULT '',
 ADD COLUMN tax_confirmed boolean NOT NULL DEFAULT false,
 ADD COLUMN shipping_minor integer CHECK(shipping_minor>=0),
 ADD COLUMN launched_at timestamptz;
