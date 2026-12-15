use platform_api::{app, state::AppState};
use sqlx::migrate::Migrator;
use sqlx::postgres::PgPoolOptions;

static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let migrate_only = match args.as_slice() {
        [] => false,
        [command] if command == "migrate" => true,
        _ => return Err("usage: platform-api [migrate]".into()),
    };

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let database_url = std::env::var("DATABASE_URL")?;

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await?;

    let local_only = std::env::var("APP_ENV").as_deref() == Ok("local");
    if migrate_only {
        MIGRATOR.run(&pool).await?;
        tracing::info!("database migrations complete");
        return Ok(());
    }

    if local_only && !platform_api::restricted(&pool).await? {
        return Err("local API requires a restricted database role".into());
    }
    let state = AppState { pool, local_only };

    let router = app::create_router(state);

    let port = match std::env::var("PORT") {
        Ok(port) => port.parse::<u16>()?,
        Err(std::env::VarError::NotPresent) => 8080,
        Err(error) => return Err(error.into()),
    };
    let address = std::net::SocketAddr::from(([0, 0, 0, 0], port));
    tracing::info!(%address, "starting API");

    let listener = tokio::net::TcpListener::bind(address).await?;
    axum::serve(listener, router).await?;

    Ok(())
}
