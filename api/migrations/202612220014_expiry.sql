ALTER TABLE checkout_orders ADD COLUMN released_at timestamptz,
 ADD CHECK(released_at IS NULL OR paid_intent IS NULL);
CREATE POLICY release_expired ON checkout_orders FOR UPDATE USING(
 account=current_setting('app.checkout_account',true) AND session_id IS NOT NULL
 AND paid_intent IS NULL AND released_at IS NULL)
 WITH CHECK(account=current_setting('app.checkout_account',true) AND released_at IS NOT NULL AND paid_intent IS NULL);
