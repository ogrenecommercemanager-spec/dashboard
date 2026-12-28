-- Keep only the aggregate Stripe deadline when bank verification affects payouts.
ALTER TABLE stripe_accounts ADD COLUMN payout_warning_at timestamptz;
