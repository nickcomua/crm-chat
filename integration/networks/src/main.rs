//! `nix run .#integration-test-networks` (or `cargo run -p
//! crm-chat-integration-networks`): runs the shared scenarios on the
//! networks `CRM_CHAT_NETWORKS` names (comma-separated; by default every
//! one with test accounts), with the test accounts under
//! `$CRM_CHAT_TEST_ACCOUNTS` (default `~/.local/share/crm-chat-dev`).
//! `CRM_CHAT_SCENARIOS` overrides the scenario directory,
//! `CRM_CHAT_PAUSE` waits so many seconds before each scenario, and
//! `CRM_CHAT_SCENARIO` (substrings, separated by `|`) narrows the scenarios
//! by name. `CRM_CHAT_LIST=1` only names the scenarios that would run, and
//! opens no account; `CRM_CHAT_LOG` prints what the crates log (`logs`).
//! `CRM_CHAT_PROVISION=1` makes, once, what a network's `network-half.json`
//! lacks and the scenarios need (the public test channel, the test forum,
//! A's mention) and writes it in (`provision`).

use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    // It takes its orders from the environment alone. An option that was meant
    // otherwise (`--help`) must not open every account there is.
    if std::env::args_os().len() > 1 {
        eprintln!("integration-test-networks takes no arguments; see src/main.rs");
        return ExitCode::from(2);
    }
    crm_chat_integration_networks::logs::start();
    match crm_chat_integration_networks::run::main().await {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("integration-test-networks: {error:#}");
            ExitCode::from(2)
        }
    }
}
