//! Online status of accounts that have it turned off on the network
//! (`scenarios/live-only/online.feature`). Each account's setting is noted
//! before it is changed, and put back by the last scenario, or by the run at
//! its end.

use anyhow::{anyhow, ensure, Context as _, Result};
use crm_chat_core::{Audience, PrivacyKey, PrivacyRule, PrivacySetting};
use crm_chat_network::Network;

use super::Args;
use crate::hands::Up;
use crate::world::{Run, World};

async fn setting(network: &dyn Network, id: &str) -> Result<PrivacySetting> {
    let privacy = network.privacy_rules();
    let privacy = privacy.ok_or_else(|| anyhow!("the network has no privacy"))?;
    let all = privacy.privacy(id).await?;
    let mut found = all.into_iter();
    found
        .find(|setting| setting.key == PrivacyKey::ActivityStatus)
        .context("the network has no switch for online status")
}

async fn set(network: &dyn Network, id: &str, audience: Audience) -> Result<()> {
    let rule = PrivacyRule {
        audience,
        always: Vec::new(),
        never: Vec::new(),
    };
    let privacy = network.privacy_rules();
    let privacy = privacy.ok_or_else(|| anyhow!("the network has no privacy"))?;
    privacy
        .set_privacy(id, PrivacyKey::ActivityStatus, rule)
        .await?;
    // The network's word for it, not ours.
    let now = setting(network, id).await?.audience;
    ensure!(now == audience, "the setting reads {now:?}");
    Ok(())
}

pub async fn both_show(w: &mut World, _: Args) -> Result<()> {
    let now = setting(w.a.as_ref(), &w.aid).await?;
    let off = now.audience == Audience::Nobody;
    w.run.up.lock().await.a_activity.get_or_insert(now);
    if off {
        println!("  A's online status was off: it is turned on");
        set(w.a.as_ref(), &w.aid, Audience::Contacts).await?;
    }
    let b = &w.b_other;
    let now = setting(b.network.as_ref(), &b.id).await?;
    let off = now.audience == Audience::Nobody;
    w.run.up.lock().await.b_activity.get_or_insert(now);
    if off {
        println!("  B's online status was off: it is turned on");
        set(b.network.as_ref(), &b.id, Audience::Contacts).await?;
    }
    Ok(())
}

pub async fn as_before(w: &mut World, _: Args) -> Result<()> {
    let before = w.run.up.lock().await.a_activity.clone();
    let before = before.context("A's online status was not noted")?;
    set(w.a.as_ref(), &w.aid, before.audience).await?;
    w.run.up.lock().await.a_activity = None;
    let before = w.run.up.lock().await.b_activity.clone();
    let before = before.context("B's online status was not noted")?;
    let b = &w.b_other;
    set(b.network.as_ref(), &b.id, before.audience).await?;
    w.run.up.lock().await.b_activity = None;
    Ok(())
}

/// Puts back what a failed scenario left changed.
pub async fn put_back(run: &Run, up: &mut Up, stayed: &mut Vec<(String, String)>) {
    if let Some(before) = up.b_activity.take() {
        println!("  putting back whether B shows when online");
        let b = &run.b;
        if let Err(error) = set(b.network.as_ref(), &b.id, before.audience).await {
            stayed.push(("whether B shows when online".into(), format!("{error:#}")));
        }
    }
    if let Some(before) = up.a_activity.take() {
        println!("  putting back whether A shows when online");
        let _ = run.a.restore().await;
        crate::world::ready(run.a.as_ref(), &run.a_id, run.connect).await;
        if let Err(error) = set(run.a.as_ref(), &run.a_id, before.audience).await {
            stayed.push(("whether A shows when online".into(), format!("{error:#}")));
        }
    }
}
