//! Discord's links opened in the app, and servers joined by their invites.
//! Leaving one is `Accounts::delete_chat`.

use crm_chat_core::{ChatKind, ChatPreview, InviteInfo, Joined, LinkTarget, Membership};
use crm_chat_network::{Error, Joining, Result};

use super::{convert_preview, strip_account_prefix, AccountRuntime, Accounts};
use crate::joining::Link;

fn said(error: crate::Error) -> Error {
    Error::new(error.to_string())
}

fn notice(reason: &str) -> LinkTarget {
    LinkTarget::Notice {
        reason: reason.to_owned(),
    }
}

impl AccountRuntime {
    /// A chat's row, once it is in the list.
    async fn row(&self, chat: &str) -> Result<Option<ChatPreview>> {
        let chats = self.client()?.chats().await.map_err(said)?;
        let mut inner = self.inner.lock().expect("discord account lock");
        Ok(chats
            .iter()
            .find(|known| known.id == chat)
            .map(|known| convert_preview(&self.id, known, &mut inner)))
    }

    /// A channel's row: its server's, under the channel's name and id.
    async fn channel_row(&self, server: &str, channel: &str) -> Result<Option<ChatPreview>> {
        let Some(row) = self.row(server).await? else {
            return Ok(None);
        };
        let state = self.client()?.state().read().await;
        let Some(topic) = state.topic(server, channel) else {
            return Ok(None);
        };
        let number = {
            let mut inner = self.inner.lock().expect("discord account lock");
            inner.topic_num(channel)
        };
        Ok(Some(ChatPreview {
            id: format!("{}~t{number}", row.id),
            title: topic.name.clone(),
            forum: false,
            ..row
        }))
    }
}

#[cfg_attr(not(target_os = "emscripten"), crm_chat_network::async_trait)]
#[cfg_attr(target_os = "emscripten", crm_chat_network::async_trait(?Send))]
impl Joining for Accounts {
    /// Discord has no channels anyone opens by a name.
    fn public_channels(&self) -> bool {
        false
    }

    fn link_hosts(&self) -> &'static [&'static str] {
        crate::joining::HOSTS
    }

    async fn membership(&self, id: &str, chat_id: &str) -> Result<Membership> {
        let rt = self.active(id).await?;
        let target = rt.resolve_target(chat_id)?;
        let chat = match target.forum_topic {
            Some((server, _)) => server,
            None => strip_account_prefix(id, chat_id)?.to_owned(),
        };
        Ok(Membership {
            member: rt.row(&chat).await?.is_some(),
            ..Membership::default()
        })
    }

    async fn open_link(&self, id: &str, url: &str) -> Result<LinkTarget> {
        let Some(link) = Link::read(url) else {
            return Ok(LinkTarget::External);
        };
        let rt = self.active(id).await?;
        let (server, channel, message) = match link {
            Link::Invite(code) => return invited(&rt, url, &code).await,
            Link::Channel {
                server,
                channel,
                message,
            } => (server, channel, message),
        };
        let row = match &server {
            Some(server) => rt.channel_row(server, &channel).await?,
            None => rt.row(&channel).await?,
        };
        let Some(chat) = row else {
            return Ok(notice("This account cannot see that chat."));
        };
        let membership = Membership::default();
        Ok(match message {
            Some(message_id) => LinkTarget::Message {
                chat,
                membership,
                message_id,
            },
            None => LinkTarget::Chat { chat, membership },
        })
    }

    async fn join_chat(&self, _id: &str, _chat_id: &str) -> Result<Joined> {
        Err(Error::new("A Discord server is joined by an invite link"))
    }

    async fn join_by_invite(&self, id: &str, link: &str) -> Result<Joined> {
        let Some(Link::Invite(code)) = Link::read(link) else {
            return Err(Error::new("This is no invite link of Discord"));
        };
        let rt = self.active(id).await?;
        let chat = rt.client()?.accept_invite(&code).await.map_err(said)?;
        let row = rt.row(&chat).await?;
        let row = row.ok_or_else(|| Error::new("The server went away again"))?;
        Ok(Joined::Joined {
            chat: Box::new(row),
        })
    }

    async fn invite_link(&self, id: &str, chat_id: &str) -> Result<String> {
        let rt = self.active(id).await?;
        let server = strip_account_prefix(id, chat_id)?;
        let server = server.split('~').next().unwrap_or(server);
        rt.client()?.make_invite(server).await.map_err(said)
    }

    async fn create_chat(&self, _: &str, _: &str, _: &str, _: bool) -> Result<ChatPreview> {
        Err(Error::unsupported("createChat"))
    }

    async fn add_member(&self, _: &str, _: &str, _: &str) -> Result<()> {
        Err(Error::unsupported("addMember"))
    }
}

async fn invited(rt: &AccountRuntime, url: &str, code: &str) -> Result<LinkTarget> {
    let invite = match rt.client()?.invite(code).await {
        Ok(invite) => invite,
        Err(crate::Error::Api { status: 404, .. }) => {
            return Ok(notice("This invite link is broken or has expired."));
        }
        Err(crate::Error::Told(reason)) => return Ok(notice(&reason)),
        Err(error) => return Err(said(error)),
    };
    let chat = match invite.server.as_ref().or(invite.channel.as_ref()) {
        Some(chat) => rt.row(chat).await?,
        None => None,
    };
    let photo = invite.icon.as_ref().map(|icon| {
        let mut inner = rt.inner.lock().expect("discord account lock");
        inner.register_file(icon, "server.png")
    });
    Ok(LinkTarget::Invite {
        invite: InviteInfo {
            link: url.trim().to_owned(),
            title: invite.title,
            kind: ChatKind::Group,
            description: invite.description,
            members: invite.members,
            photo,
            mini: None,
            request: invite.asks,
            member: chat.is_some(),
        },
        chat,
    })
}
