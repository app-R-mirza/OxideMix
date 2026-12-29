use oxidemix_control::{
    build_router, parse_bind_addr, resolve_allowed_origins, resolve_bind_addr, AppState,
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bind_raw = resolve_bind_addr();
    let bind_addr = parse_bind_addr(&bind_raw)?;
    let allowed_origins = resolve_allowed_origins();
    let state = AppState::with_default_minimal(allowed_origins);
    #[cfg(feature = "tcp_api")]
    let tcp_state = state.clone();
    let app = build_router(state);

    let listener = tokio::net::TcpListener::bind(bind_addr).await?;
    println!("oxidemix-control listening on http://{bind_addr}");

    #[cfg(feature = "tcp_api")]
    {
        let tcp_raw = std::env::var("OXIDEMIX_TCP_BIND")
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| oxidemix_control::tcp_api::DEFAULT_TCP_API_ADDR.to_owned());
        let tcp_addr = parse_bind_addr(&tcp_raw)?;
        if !oxidemix_control::is_lan_or_loopback_ip(tcp_addr.ip()) {
            return Err(format!("refusing non-LAN TCP API bind address: {tcp_addr}").into());
        }
        let tcp_listener = tokio::net::TcpListener::bind(tcp_addr).await?;
        println!("oxidemix-control TCP API listening on {tcp_addr}");
        tokio::spawn(async move {
            let _ = oxidemix_control::tcp_api::serve_tcp_api(tcp_listener, tcp_state).await;
        });
    }

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
}
