use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use fenix_server::config::{self, Config, Paths};
use fenix_server::{State, db, http, push};

const USAGE: &str = "usage:
  fenix-server init --data DIR --name NAME --public-url URL [--listen ADDR]
  fenix-server run --data DIR";

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
    let mut args = std::env::args().skip(1);
    let cmd = args.next().unwrap_or_default();
    let mut opts = std::collections::HashMap::new();
    while let Some(k) = args.next() {
        let Some(k) = k.strip_prefix("--") else {
            bail!("unexpected argument {k}\n{USAGE}")
        };
        let v = args
            .next()
            .with_context(|| format!("--{k} needs a value"))?;
        opts.insert(k.to_owned(), v);
    }
    let data = PathBuf::from(opts.remove("data").context(USAGE)?);
    let paths = Paths::new(data);
    match cmd.as_str() {
        "init" => {
            let cfg = Config {
                name: opts.remove("name").context("--name is required")?,
                public_url: opts
                    .remove("public-url")
                    .context("--public-url is required")?,
                listen: opts
                    .remove("listen")
                    .as_deref()
                    .unwrap_or("127.0.0.1:8080")
                    .parse()
                    .context("--listen")?,
                open_registration: true,
                voice_udp: config::default_voice_udp(),
                voice_host: None,
                push_allow_http: false,
            };
            let id = config::init(&paths, &cfg)?;
            db::Db::open(&paths.db())?;
            println!(
                "Instance {} created in {} (key fingerprint {}).",
                id.name,
                paths.dir.display(),
                id.fingerprint()
            );
            Ok(())
        }
        "run" => run(paths),
        _ => bail!("{USAGE}"),
    }
}

#[tokio::main]
async fn run(paths: Paths) -> Result<()> {
    let (cfg, id) = config::load(&paths)?;
    let db = db::Db::open(&paths.db())?;
    let listen = cfg.listen;
    let push = push::Push::load_or_create(&paths.vapid(), cfg.push_allow_http)?;
    let state = State::new(cfg, id, db, paths.dir.join("media"), push)?;
    tracing::info!(name = %state.id.name, fingerprint = %state.id.fingerprint(), %listen, "fenix-server starting");
    let listener = tokio::net::TcpListener::bind(listen).await?;
    axum::serve(listener, http::router(state))
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

async fn shutdown() {
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .expect("SIGTERM handler");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
    }
    tracing::info!("shutting down");
}
