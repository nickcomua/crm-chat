//! The network half of the integration test (decisions 3, 9 and 10 of
//! `docs/plans/network-contract.md`): the shared scenarios
//! (`scenarios/*.feature`, not `ui-only/`) run against each network through
//! the `Network` trait, A being a saved test account, B (and "A elsewhere",
//! and the stranger) [`Peer`](crm_chat_network::peer::Peer)s of other saved
//! accounts. Every step of `scenarios/STEPS.md` is bound in [`steps`];
//! [`run`] runs the scenarios once per network and dialog kind, skipping
//! (and reporting) those whose `@needs:` the run lacks.

pub mod config;
mod files;
pub mod groups;
pub mod hands;
pub mod logs;
pub mod provision;
pub mod registry;
pub mod run;
pub mod sentence;
pub mod servers;
pub mod steps;
pub mod text;
pub mod world;
