use oxidemix_control::{
    build_router, parse_bind_addr, resolve_allowed_origins, resolve_bind_addr, AppState,
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bind_raw = resolve_bind_addr();
    let bind_addr = parse_bind_addr(&bind_raw)?;
    let allowed_origins = resolve_allowed_origins();
    let state = AppState::with_default_minimal(allowed_origins);
    let app = build_router(state);

    let listener = tokio::net::TcpListener::bind(bind_addr).await?;
    println!("oxidemix-control listening on http://{bind_addr}");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
}
