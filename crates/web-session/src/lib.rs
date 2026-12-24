//! A login taken over from a network's own page (`finish_window` of the
//! network contract), for networks on the account kit whose web client this
//! app works as: its cookies, sent and renewed by a browser's rules
//! ([`Session`]), and requests as the browser that logged in ([`Browser`]).

mod browser;
mod keeper;
mod session;

pub use browser::{Ask, Browser};
pub use keeper::Keeper;
pub use session::{now, Session, FILE};
