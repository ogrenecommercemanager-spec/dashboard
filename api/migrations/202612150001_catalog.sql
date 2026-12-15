CREATE TABLE users (
    id uuid PRIMARY KEY,
    auth_provider text NOT NULL,
    provider_subject text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (auth_provider, provider_subject)
);
CREATE TABLE memberships (
    id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users(id),
    business_id uuid NOT NULL REFERENCES businesses(id),
    role text NOT NULL,
    status text NOT NULL,
    UNIQUE (user_id, business_id)
);
CREATE TABLE products (
    id uuid PRIMARY KEY,
    business_id uuid NOT NULL REFERENCES businesses(id),
    name text NOT NULL CHECK (btrim(name) <> ''),
    slug text NOT NULL CHECK (btrim(slug) <> ''),
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (business_id, slug)
);

ALTER TABLE users ENABLE ROW LEVEL SECURITY;
ALTER TABLE users FORCE ROW LEVEL SECURITY;
CREATE POLICY own_identity ON users FOR SELECT USING (
    auth_provider = 'local' AND provider_subject = current_setting('app.subject', true)
);
ALTER TABLE memberships ENABLE ROW LEVEL SECURITY;
ALTER TABLE memberships FORCE ROW LEVEL SECURITY;
CREATE POLICY own_memberships ON memberships FOR SELECT USING (
    EXISTS (SELECT FROM users WHERE users.id = memberships.user_id)
);
ALTER TABLE products ENABLE ROW LEVEL SECURITY;
ALTER TABLE products FORCE ROW LEVEL SECURITY;
CREATE POLICY catalog_read ON products FOR SELECT USING (
    business_id = nullif(current_setting('app.business_id', true), '')::uuid
    AND EXISTS (SELECT FROM memberships m WHERE m.business_id = products.business_id
                AND m.status = 'active' AND m.role = 'owner')
);
