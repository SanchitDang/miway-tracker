use std::{
    error::Error,
    io::{IsTerminal, stdout},
    net::Ipv4Addr,
    process::ExitCode,
};

use miway_backend::{api, config::Config};
use tokio::{net::TcpListener, signal};
use tracing_subscriber::EnvFilter;

// `async fn` only describes work; something has to run it. This macro starts
// Tokio, the runtime that plays the role of Node's event loop, but across
// several threads.
#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        // Colour codes are unreadable in a host's log viewer.
        .with_ansi(stdout().is_terminal())
        .init();

    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "server failed");
            ExitCode::FAILURE
        }
    }
}

/// Returning `Result` lets `?` stop at the first error. `Box<dyn Error>` holds
/// any error type, which suits the outermost layer of a program.
async fn run() -> Result<(), Box<dyn Error>> {
    let config = Config::from_env()?;
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, config.port)).await?;
    tracing::info!(address = %listener.local_addr()?, "server listening");

    axum::serve(listener, api::router(&config))
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    tracing::info!("server stopped");
    Ok(())
}

/// Completes on Ctrl+C, or on the SIGTERM that hosts send before a restart, so
/// that requests already in progress can finish.
async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = signal::ctrl_c().await {
            tracing::error!(%error, "cannot listen for Ctrl+C");
            // Never complete: a failed listener must not look like a signal.
            std::future::pending::<()>().await;
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match signal::unix::signal(signal::unix::SignalKind::terminate()) {
            Ok(mut stream) => {
                stream.recv().await;
            }
            Err(error) => {
                tracing::error!(%error, "cannot listen for SIGTERM");
                std::future::pending::<()>().await;
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    // Waits for whichever finishes first, like `Promise.race`.
    tokio::select! {
        () = ctrl_c => {}
        () = terminate => {}
    }
    tracing::info!("shutting down");
}
