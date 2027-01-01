//! Logging in, through the trait, on a fresh data directory (the
//! network's `login/`): the run's own session of A is never logged out by
//! a login scenario. The code is read from A's second session (the
//! network's service chat, `login.code_chat`).

use std::time::Duration;

use anyhow::{anyhow, bail, ensure, Context as _, Result};
use crm_chat_core::{AuthStep, Connection};
use crm_chat_network::{LoginInput, LoginMethod, WindowLogin};

use super::Args;
use crate::eventually;
use crate::world::{unix_now, Login, World, CONNECT};

#[derive(Debug, Clone, Copy)]
pub enum How {
    Qr,
    Phone,
    /// With the number too; the code is typed on the phone.
    PairCode,
    Window,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Code,
    Email,
    EmailCode,
    Password,
}

fn login(w: &mut World) -> Result<&mut Login> {
    w.login
        .as_mut()
        .ok_or_else(|| anyhow!("A is not logging in (\"A is logged out\" first)"))
}

/// Setup (the scenario's first step): a fresh client with no session.
/// Check (after "A logs out" or a session ended): A is not listed.
pub async fn logged_out(w: &mut World, a: Args) -> Result<()> {
    if w.steps > 1 {
        return eventually!(a.bound(), {
            let state = w.a.connection(&w.aid).await;
            let listed = match w.a.restore().await {
                Ok(accounts) => accounts.iter().any(|x| x.id == w.aid),
                Err(_) => false,
            };
            ensure!(
                !listed || matches!(state, Ok(Connection::LoggedOut)),
                "A is still logged in ({state:?})"
            );
            Ok(())
        });
    }
    fresh_login(w).await
}

/// A fresh client with no session, to log A in on (`login/`).
async fn fresh_login(w: &mut World) -> Result<()> {
    let dir = w.run.dir.join("login");
    if dir.exists() {
        std::fs::remove_dir_all(&dir).with_context(|| format!("clearing {}", dir.display()))?;
    }
    std::fs::create_dir_all(&dir)?;
    let network = (w.run.open)(dir.clone()).await?;
    let accounts = network.restore().await?;
    ensure!(
        accounts.is_empty(),
        "a fresh data directory has accounts: {accounts:?}"
    );
    w.login = Some(Login {
        network,
        id: format!("login-{}", w.nonce.tag("").trim_start_matches(" ·")),
        dir,
        steps: Vec::new(),
        last: Err("not begun".into()),
        phone: w.run.config.login.phone.clone(),
        begun: unix_now(),
    });
    Ok(())
}

pub async fn has_password(w: &mut World, _: Args) -> Result<()> {
    let config = w.run.config.login.clone();
    ensure!(
        config.password.is_some() && config.password_phone.is_some(),
        "login.password and login.password_phone are not configured"
    );
    login(w)?.phone = config.password_phone;
    Ok(())
}

pub async fn wants_email(w: &mut World, _: Args) -> Result<()> {
    let email = email(w)?;
    let _ = std::fs::remove_file(w.run.dir.join(&email.code_file));
    login(w)?.phone = Some(email.phone);
    Ok(())
}

fn email(w: &World) -> Result<crate::config::EmailLogin> {
    w.run
        .config
        .login
        .email
        .clone()
        .ok_or_else(|| anyhow!("login.email is not configured"))
}

fn record(login: &mut Login, answer: crm_chat_network::Result<AuthStep>) {
    login.last = answer.map_err(|e| e.to_string());
    if let Ok(step) = &login.last {
        login.steps.push(step.clone());
    }
}

pub async fn begin(w: &mut World, _: Args, how: How) -> Result<()> {
    let login = login(w)?;
    let method = match how {
        How::Qr => LoginMethod::Qr,
        How::Phone | How::PairCode => LoginMethod::Phone {
            phone: login
                .phone
                .clone()
                .ok_or_else(|| anyhow!("login.phone is not configured"))?,
        },
        How::Window => LoginMethod::Window,
    };
    login.begun = unix_now();
    let answer = login.network.begin_login(&login.id, method).await;
    record(login, answer);
    if let Err(error) = &login.last {
        bail!("begin_login: {error}");
    }
    Ok(())
}

/// The newest QR link asked for so far.
fn qr_links(login: &Login) -> Vec<String> {
    login
        .steps
        .iter()
        .filter_map(|s| match s {
            AuthStep::Qr { link, .. } => Some(link.clone()),
            _ => None,
        })
        .collect()
}

pub async fn shown_qr(w: &mut World, a: Args, different: bool) -> Result<()> {
    let first = qr_links(login(w)?).first().cloned();
    eventually!(a.bound(), {
        let login = w.login.as_mut().ok_or_else(|| anyhow!("not logging in"))?;
        if !different && first.is_some() {
            return Ok(());
        }
        let answer = login.network.poll(&login.id).await;
        record(login, answer);
        let links = qr_links(login);
        ensure!(!links.is_empty(), "A is shown no QR code: {:?}", login.last);
        if different {
            ensure!(
                links.iter().any(|l| Some(l) != first.as_ref()),
                "the QR code has not changed"
            );
        }
        Ok(())
    })
}

/// The code WhatsApp gives for the phone. Nothing types it there: the login
/// goes with the run.
pub async fn shown_pair_code(w: &mut World, a: Args) -> Result<()> {
    eventually!(a.bound(), {
        let login = w.login.as_mut().ok_or_else(|| anyhow!("not logging in"))?;
        if let Ok(AuthStep::PairCode { code, .. }) = &login.last {
            // Not the code itself: it lets a device in.
            ensure!(code.len() >= 8, "the code has {} characters", code.len());
            return Ok(());
        }
        let answer = login.network.poll(&login.id).await;
        record(login, answer);
        bail!("A is shown no code to type on its phone")
    })
}

pub async fn approves(w: &mut World, _: Args) -> Result<()> {
    let link = qr_links(login(w)?)
        .last()
        .cloned()
        .ok_or_else(|| anyhow!("A was shown no QR code"))?;
    let other = w
        .run
        .elsewhere
        .clone()
        .ok_or_else(|| anyhow!("the run has no second session of A"))?;
    let approve = other
        .network
        .approve_login()
        .ok_or_else(|| anyhow!("the network has no approveLogin"))?;
    approve.confirm_qr(&other.id, &link).await?;
    Ok(())
}

fn asks(step: &AuthStep, ask: Ask) -> bool {
    matches!(
        (step, ask),
        (AuthStep::Code { .. }, Ask::Code)
            | (AuthStep::Email { .. }, Ask::Email)
            | (AuthStep::EmailCode { .. }, Ask::EmailCode)
            | (AuthStep::Password { .. }, Ask::Password)
    )
}

pub async fn asked(w: &mut World, a: Args, ask: Ask, again: bool) -> Result<()> {
    if again {
        // `AuthStep` has no error: the wrong answer was refused, and the
        // login still asks the same.
        let login = login(w)?;
        ensure!(
            login.last.is_err(),
            "the wrong {ask:?} was not refused: {:?}",
            login.last
        );
    }
    eventually!(a.bound(), {
        let login = w.login.as_mut().ok_or_else(|| anyhow!("not logging in"))?;
        if let Ok(step) = &login.last {
            if asks(step, ask) {
                return Ok(());
            }
        }
        let answer = login.network.poll(&login.id).await;
        let step = answer.map_err(|e| anyhow!("poll: {e}"))?;
        login.steps.push(step.clone());
        ensure!(asks(&step, ask), "A is asked {step:?}, not for a {ask:?}");
        Ok(())
    })
}

/// The login code the network sent to A's other session.
async fn sent_code(w: &World, since: i32) -> Result<String> {
    let other = w
        .run
        .elsewhere
        .clone()
        .ok_or_else(|| anyhow!("the code is read on A's second session; none is configured"))?;
    let chat = w
        .run
        .config
        .login
        .code_chat
        .clone()
        .ok_or_else(|| anyhow!("login.code_chat is not configured"))?;
    let digits = regex::Regex::new(r"\b(\d{5,6})\b").expect("valid");
    eventually!(Duration::from_secs(60), {
        let messages = other.network.messages(&other.id, &chat, None).await?;
        messages
            .iter()
            .rev()
            .filter(|m| m.date >= since - 5)
            .find_map(|m| digits.captures(&m.text).map(|c| c[1].to_owned()))
            .ok_or_else(|| anyhow!("no login code in {chat} yet"))
    })
}

pub async fn enters(w: &mut World, _: Args, ask: Ask, right: bool) -> Result<()> {
    let input = match (ask, right) {
        (Ask::Email, false) => LoginInput::Email {
            address: "nobody".into(),
        },
        (Ask::Email, true) => LoginInput::Email {
            address: email(w)?.address,
        },
        (Ask::EmailCode, true) => {
            let file = w.run.dir.join(email(w)?.code_file);
            let code = eventually!(Duration::from_secs(120), {
                std::fs::read_to_string(&file)
                    .with_context(|| format!("no e-mail code in {} yet", file.display()))
            })?;
            LoginInput::Code { code }
        }
        (Ask::Code | Ask::EmailCode, false) => LoginInput::Code {
            code: "00000".into(),
        },
        (Ask::Code, true) => {
            let since = login(w)?.begun;
            LoginInput::Code {
                code: sent_code(w, since).await?,
            }
        }
        (Ask::Password, false) => LoginInput::Password {
            password: format!("wrong {}", w.tag("password")),
        },
        (Ask::Password, true) => LoginInput::Password {
            password: w
                .run
                .config
                .login
                .password
                .clone()
                .ok_or_else(|| anyhow!("login.password is not configured"))?,
        },
    };
    let login = login(w)?;
    let answer = login.network.submit(&login.id, input).await;
    record(login, answer);
    if right {
        if let Err(error) = &login.last {
            bail!("the right {ask:?} was refused: {error}");
        }
    }
    Ok(())
}

pub async fn asked_window(w: &mut World, a: Args) -> Result<()> {
    eventually!(a.bound(), {
        let login = w.login.as_ref().ok_or_else(|| anyhow!("not logging in"))?;
        ensure!(
            matches!(login.last, Ok(AuthStep::Window { .. })),
            "A is asked {:?}",
            login.last
        );
        ensure!(
            login.network.login_page().is_some(),
            "the network has no login page"
        );
        Ok(())
    })
}

pub async fn hands_back(w: &mut World, _: Args) -> Result<()> {
    let file =
        w.run.config.login.window.clone().ok_or_else(|| {
            anyhow!("login.window (the saved login page session) is not configured")
        })?;
    let path = w.run.dir.join(file);
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    let saved: WindowLogin =
        serde_json::from_str(&text).with_context(|| format!("in {}", path.display()))?;
    let login = login(w)?;
    let answer = login.network.finish_window(&login.id, saved).await;
    match answer {
        Ok(Some(step)) => record(login, Ok(step)),
        Ok(None) => {}
        Err(error) => bail!("finish_window: {error}"),
    }
    Ok(())
}

pub async fn logged_in(w: &mut World, a: Args) -> Result<()> {
    if w.login.is_some() {
        let account = eventually!(a.bound(), {
            let login = w.login.as_mut().ok_or_else(|| anyhow!("not logging in"))?;
            if let Ok(AuthStep::Authorized { account }) = &login.last {
                return Ok(account.clone());
            }
            let step = login
                .network
                .poll(&login.id)
                .await
                .map_err(|e| anyhow!("poll: {e}"))?;
            login.steps.push(step.clone());
            login.last = Ok(step.clone());
            match step {
                AuthStep::Authorized { account } => Ok(account),
                other => bail!("A is at {other:?}"),
            }
        })?;
        // From here on A is the new session.
        let network = w.login.as_ref().expect("checked").network.clone();
        w.stop_a_pump();
        w.a = network;
        w.aid = account.id;
        w.come_online(false).await?;
    }
    eventually!(CONNECT.max(a.bound()), {
        let state = w.connection().await?;
        ensure!(
            state != Connection::LoggedOut,
            "A's connection is {state:?}"
        );
        Ok(())
    })
}

/// A session of A that a scenario may lose ("A logs out", "A elsewhere
/// ends A's session here"), on a network that does not allow losing the
/// run's own (`allow_logout`): a fresh client logged in by a QR code that
/// A's second session approves (`approveLogin`), as "Logging in by a QR
/// code" does. From here on A is that session.
pub async fn disposable(w: &mut World) -> Result<()> {
    if w.run.config.allow_logout || w.login.is_some() {
        return Ok(());
    }
    let other = w.run.elsewhere.clone().ok_or_else(|| {
        anyhow!(
            "refusing to lose the test account's session (allow_logout), and there is no \
             second session of A to approve a disposable one"
        )
    })?;
    let approve = other.network.approve_login().ok_or_else(|| {
        anyhow!("refusing to lose the test account's session (allow_logout), and the network has no approveLogin to make a disposable one")
    })?;
    fresh_login(w).await?;
    {
        let login = login(w)?;
        let answer = login.network.begin_login(&login.id, LoginMethod::Qr).await;
        record(login, answer);
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    let link = loop {
        let login = login(w)?;
        if let Some(link) = qr_links(login).last() {
            break link.clone();
        }
        ensure!(
            std::time::Instant::now() < deadline,
            "no QR code for a disposable session: {:?}",
            login.last
        );
        tokio::time::sleep(crate::world::POLL).await;
        let answer = login.network.poll(&login.id).await;
        record(login, answer);
    };
    approve.confirm_qr(&other.id, &link).await?;
    logged_in(
        w,
        Args {
            within: Some(Duration::from_secs(60)),
            ..Args::default()
        },
    )
    .await?;
    w.come_online(true).await?;
    Ok(())
}

pub async fn ends_session(w: &mut World, _: Args) -> Result<()> {
    disposable(w).await?;
    let other = w
        .run
        .elsewhere
        .clone()
        .ok_or_else(|| anyhow!("the run has no second session of A"))?;
    let here =
        w.a.approve_login()
            .ok_or_else(|| anyhow!("the network has no approveLogin"))?
            .this_session(&w.aid)
            .await?;
    other
        .network
        .approve_login()
        .ok_or_else(|| anyhow!("the network has no approveLogin"))?
        .end_session(&other.id, &here)
        .await?;
    Ok(())
}
