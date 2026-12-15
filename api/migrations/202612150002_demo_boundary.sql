-- Legacy rows stay intact. Only fixtures explicitly created by the demo route are public locally.
ALTER TABLE businesses ADD COLUMN local_demo boolean NOT NULL DEFAULT false;
ALTER TABLE businesses ENABLE ROW LEVEL SECURITY;
ALTER TABLE businesses FORCE ROW LEVEL SECURITY;
CREATE POLICY demo_lookup ON businesses FOR SELECT USING (local_demo);
CREATE POLICY demo_create ON businesses FOR INSERT WITH CHECK (local_demo);
