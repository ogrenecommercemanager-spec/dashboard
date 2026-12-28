-- Admin-only synthetic successful first public deployment. No merchant endpoint.
INSERT INTO trial_events(business_id,revision,request_id,recorded_at,ends_at)
SELECT :'business'::uuid,1,:'event'::uuid,now(),now()+interval '1440 hours'
WHERE EXISTS (SELECT FROM pricing_events WHERE business_id=:'business'::uuid AND action='accept')
ON CONFLICT (business_id,revision) DO NOTHING;
