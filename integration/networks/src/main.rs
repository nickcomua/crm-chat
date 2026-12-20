//! `nix run .#integration-test-networks` (or `cargo run -p
//! crm-chat-integration-networks`): runs the shared scenarios on the
//! networks `CRM_CHAT_NETWORKS` names (comma-separated; by default every
//! one with test accounts), with the test accounts under
//! `$CRM_CHAT_TEST_ACCOUNTS` (default `~/.local/share/crm-chat-dev`).
//! `CRM_CHAT_SCENARIOS` overrides the scenario directory and
//! `CRM_CHAT_SCENARIO` (a substring, or several as `a|b`) narrows the
//! scenarios by name.

use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    match crm_chat_integration_networks::run::main().await {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("integration-test-networks: {error:#}");
            ExitCode::from(2)
        }
    }
}
