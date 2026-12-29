-- Simulated first purchase only. No financial ledger, inventory or fulfillment effects.
CREATE TABLE onboarding_rehearsals (
    business_id uuid PRIMARY KEY REFERENCES onboarding_sessions(business_id),
    order_id uuid UNIQUE NOT NULL,
    payment_id uuid UNIQUE NOT NULL,
    amount_minor integer NOT NULL CHECK(amount_minor>0),
    created_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY(business_id,order_id) REFERENCES catalog_drafts(business_id,id)
);
ALTER TABLE onboarding_rehearsals ENABLE ROW LEVEL SECURITY;
ALTER TABLE onboarding_rehearsals FORCE ROW LEVEL SECURITY;
CREATE POLICY rehearsal_owner ON onboarding_rehearsals USING (staff_role(business_id,'{owner}'));
