-- Compose contract tests only. Synthetic pairing, no simulator or worker required.
INSERT INTO notification_devices (id, business_id, user_id, simulator)
VALUES ('90000000-0000-4000-8000-000000000001',
        '10000000-0000-4000-8000-000000000001',
        '20000000-0000-4000-8000-000000000001',
        '90000000-0000-4000-8000-000000000002')
ON CONFLICT (id) DO NOTHING;
