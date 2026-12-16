-- Disposable SQLx databases only. Keep the founder revocation tests valid.
WITH successor AS (
 INSERT INTO users(id,auth_provider,provider_subject)
 VALUES(gen_random_uuid(),'firebase-emulator',gen_random_uuid()::text) RETURNING id
), promoted AS (
 INSERT INTO memberships(id,user_id,business_id,role,status)
 SELECT gen_random_uuid(),id,$1,'owner','active' FROM successor
 RETURNING user_id,business_id
)
UPDATE businesses b SET primary_owner_id=p.user_id FROM promoted p WHERE b.id=p.business_id
