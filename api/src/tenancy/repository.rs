use sqlx::PgConnection;
use uuid::Uuid;

pub async fn set_context(
    db: &mut PgConnection,
    subject: &super::Identity,
    business: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT set_config('app.subject',$1,true), set_config('app.business_id',$2,true), set_config('app.provider',$3,true)")
        .bind(&subject.uid)
        .bind(business.to_string()).bind(subject.provider)
        .execute(db)
        .await?;
    Ok(())
}

pub(super) async fn active_membership(
    db: &mut PgConnection,
    subject: &super::Identity,
    business: Uuid,
) -> Result<Option<(String, Option<String>)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT m.role,b.name FROM memberships m JOIN users u ON u.id=m.user_id
 LEFT JOIN businesses b ON b.id=m.business_id
 WHERE u.auth_provider=identity_provider() AND u.provider_subject=$1 AND m.business_id=$2
 AND m.status='active'",
    )
    .bind(&subject.uid)
    .bind(business)
    .fetch_optional(db)
    .await
}

pub async fn restricted(pool: &sqlx::PgPool) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT NOT rolsuper AND NOT rolbypassrls
 AND NOT EXISTS (SELECT FROM pg_class WHERE relname IN ('provisioning_operations','catalog_drafts','generation_usage','generation_allowances','verification_challenges','onboarding_rehearsals','onboarding_sessions','onboarding_step_events','domain_records','storefronts','notification_devices','notification_contacts','notification_outbox','notification_deliveries','notification_history','payment_exceptions','fulfillment_work','fulfillments','merchant_transfers','statement_inputs','refund_requests','billing_failures','billing_reviews','billing_notices','billing_exemptions','billing_schedules','payment_ledger','checkout_offers','checkout_orders','billing_setup','trial_events','pricing_access','pricing_events','stripe_accounts','stripe_events','agent_controls','agent_reviews','agent_events','delegated_agent_grants','inventory_movements','invitations','users','memberships','product_variants','products','businesses','audit_events','orders','order_items','outbox_events')
 AND pg_has_role(current_user,relowner,'MEMBER'))
 FROM pg_roles WHERE rolname=current_user").fetch_one(pool).await
}
