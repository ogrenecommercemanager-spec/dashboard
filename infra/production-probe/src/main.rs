use axum::{http::StatusCode, routing::get, Router};
use sha2::{Digest, Sha256};

const SECRET_PATH: &str = "/var/run/oem-probe/check";
const EXPECTED_DIGEST: &str = "f69260eb2db6c411dc466864d1542b50d4bb9777dce3304c9ae463d140db9c4d";

async fn readiness() -> StatusCode {
    let Ok(contents) = tokio::fs::read(SECRET_PATH).await else {
        return StatusCode::SERVICE_UNAVAILABLE;
    };

    if format!("{:x}", Sha256::digest(contents)) == EXPECTED_DIGEST {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let port = match std::env::var("PORT") {
        Ok(port) => port.parse::<u16>()?,
        Err(std::env::VarError::NotPresent) => 8080,
        Err(error) => return Err(error.into()),
    };
    let address = std::net::SocketAddr::from(([0, 0, 0, 0], port));
    let listener = tokio::net::TcpListener::bind(address).await?;
    axum::serve(listener, Router::new().route("/readyz", get(readiness))).await?;
    Ok(())
}
