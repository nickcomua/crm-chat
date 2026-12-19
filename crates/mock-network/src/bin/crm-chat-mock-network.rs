//! The mock network's standalone host: serves the control port on a
//! world's root while the shell that normally holds it is closed.
//!
//! `crm-chat-mock-network --root <dir> [--port <port>]` (the port also from
//! `CRM_CHAT_MOCK_PORT`). Exits after `POST /world/shutdown`, the world
//! saved.

use std::path::PathBuf;

use crm_chat_mock_network::MockNetwork;

#[tokio::main]
async fn main() {
    let mut root: Option<PathBuf> = None;
    let mut port: Option<u16> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--root" => root = args.next().map(PathBuf::from),
            "--port" => port = args.next().and_then(|p| p.parse().ok()),
            other => {
                eprintln!("mock-network: unknown argument {other}");
                std::process::exit(2);
            }
        }
    }
    let Some(root) = root else {
        eprintln!("usage: crm-chat-mock-network --root <dir> [--port <port>]");
        std::process::exit(2);
    };
    let network = MockNetwork::new(root);
    let started = match port {
        Some(port) => network.start_control_on(port).await,
        None => network.start_control().await,
    };
    if let Err(error) = started {
        eprintln!("mock-network: cannot listen: {error}");
        std::process::exit(1);
    }
    network.shutdown_requested().await;
    // Let the answer to `shutdown` go out.
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
}
