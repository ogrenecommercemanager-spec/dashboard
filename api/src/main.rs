use platform_api::{app, state::AppState};
use sqlx::migrate::Migrator;
use sqlx::postgres::PgPoolOptions;

static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let migrate_only = match args.as_slice() {
        [] => false,
        [command] if command == "reconcile" => false,
        [command, ..]
            if matches!(
                command.as_str(),
                "push-once" | "email-once" | "notify-once" | "notify-review" | "notify-repair"
            ) =>
        {
            false
        }
        [command] if command == "migrate" => true,
        _ => return Err("usage: platform-api [migrate]".into()),
    };

    tracing_subscriber::fmt()
        .json()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,platform_api=info".into())
                .add_directive("sqlx::query=off".parse()?)
                .add_directive("reqwest=off".parse()?)
                .add_directive("hyper=off".parse()?),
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
    if !args.is_empty() {
        if !local_only {
            return Err("Worker commands are local only".into());
        }
        if args[0] == "reconcile" {
            println!("{}", platform_api::reconcile::run(&pool).await?);
        } else {
            println!(
                "{}",
                platform_api::notifications::command(&pool, &args).await?
            );
        }
        return Ok(());
    }
    let state = AppState { pool, local_only };

    let project = std::env::var("OEM_FIREBASE_PROJECT");
    let owner_mode = project.is_ok();
    let router = match project {
        Ok(id) if local_only => {
            let demo = id == "demo-oem-031";
            let router = app::owner_router(state, platform_api::firebase::Verifier::new(id)?);
            if let Ok(capability) = std::env::var("OEM_DEMO_PREVIEW_SESSION") {
                if !demo {
                    return Err("Preview lab requires the demo emulator".into());
                }
                router.layer(axum::Extension(platform_api::storefronts::LocalProvider {
                    capability: capability.parse()?,
                    adapter_port: std::env::var("OEM_DEMO_ADAPTER_PORT")?.parse()?,
                    preview_port: std::env::var("OEM_DEMO_PREVIEW_PORT")?.parse()?,
                }))
            } else {
                router
            }
        }
        Err(std::env::VarError::NotPresent) => app::create_router(state),
        _ => return Err("owner tracer requires a local Firebase configuration".into()),
    };

    let port = match std::env::var("PORT") {
        Ok(port) => port.parse::<u16>()?,
        Err(std::env::VarError::NotPresent) => 8080,
        Err(error) => return Err(error.into()),
    };
    let address = std::net::SocketAddr::from((
        if owner_mode {
            [127, 0, 0, 1]
        } else {
            [0, 0, 0, 0]
        },
        port,
    ));
    tracing::info!(%address, "starting API");

    let listener = tokio::net::TcpListener::bind(address).await?;
    axum::serve(listener, router).await?;

    Ok(())
}
