//! The Instagram account client: its directory, the web session, and the
//! operations the page model needs.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use url::Url;

use crate::meta::graphql::{Operation, PageRequests};
use crate::meta::http::{Fetch, Http};
use crate::meta::page::PageConfig;
use crate::session::Session;
use crate::{Error, ORIGIN};

/// Who is logged in, as the inbox page says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Viewer {
    /// Instagram's user id (`ds_user_id`).
    pub user_id: String,
    pub username: String,
    pub name: String,
    /// The `17841…` id Direct knows the account by (`NON_FACEBOOK_USER_ID`).
    pub igid: String,
}

/// `PolarisViewer`: the logged-in Instagram user, as the page has it.
#[derive(Debug, Clone, serde::Deserialize)]
struct PolarisViewer {
    data: Option<PolarisViewerData>,
}

#[derive(Debug, Clone, serde::Deserialize)]
struct PolarisViewerData {
    id: String,
    username: String,
    #[serde(default)]
    full_name: String,
}

pub struct Client {
    dir: PathBuf,
    http: Http,
    page: Mutex<Option<PageConfig>>,
    /// The page's request state, once `connect` loaded the inbox page.
    requests: Mutex<Option<std::sync::Arc<PageRequests>>>,
}

fn origin() -> Url {
    Url::parse(ORIGIN).expect("ORIGIN is a URL")
}

fn inbox_url() -> Url {
    origin().join("/direct/inbox/").expect("inbox URL")
}

impl Client {
    /// Saves `session` in `dir` and opens it.
    pub fn login(dir: &Path, session: Session) -> Result<Self, Error> {
        session.save(dir)?;
        Self::from_session(dir, session)
    }

    /// Opens the account saved in `dir`.
    pub fn open(dir: &Path) -> Result<Self, Error> {
        let session = Session::load(dir)?
            .ok_or_else(|| Error::Session(format!("no session in {}: log in first", dir.display())))?;
        Self::from_session(dir, session)
    }

    fn from_session(dir: &Path, session: Session) -> Result<Self, Error> {
        Ok(Self {
            dir: dir.to_owned(),
            http: Http::new(session.cookies, session.identity, origin())?,
            page: Mutex::new(None),
            requests: Mutex::new(None),
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The account's HTTP client, for development tools.
    pub fn http(&self) -> &Http {
        &self.http
    }

    /// Instagram's user id of this account.
    pub fn user_id(&self) -> String {
        self.http.cookie("ds_user_id").unwrap_or_default()
    }

    /// Saves the cookies when a response changed them.
    pub(crate) fn save_cookies(&self) -> Result<(), Error> {
        if self.http.take_changed() {
            Session {
                user_id: self.user_id(),
                cookies: self.http.cookies(),
                identity: self.http.identity().clone(),
            }
            .save(&self.dir)?;
        }
        Ok(())
    }

    /// Loads the inbox page, as the browser does when it opens Direct, and
    /// keeps its configuration for later requests.
    pub async fn connect(&self) -> Result<Viewer, Error> {
        let reply = self.http.get(inbox_url(), Fetch::Document).await?;
        self.save_cookies()?;
        let path = reply.url.path();
        if path.starts_with("/accounts/login") {
            return Err(Error::LoggedOut(format!("the inbox redirects to {}", reply.url)));
        }
        if path.starts_with("/challenge")
            || path.starts_with("/auth_platform")
            || path.contains("checkpoint")
        {
            return Err(Error::Checkpoint(reply.url.to_string()));
        }
        if !(200..300).contains(&reply.status) {
            return Err(Error::Http(format!("the inbox page answered {}", reply.status)));
        }
        let html = reply.text();
        let page = PageConfig::parse(&html)?;
        if !page.logged_in() {
            return Err(Error::LoggedOut("the inbox page has no logged-in user".into()));
        }
        let data = crate::meta::page::define::<PolarisViewer>(&html, "PolarisViewer")
            .and_then(|v| v.data)
            .ok_or_else(|| Error::Protocol("the inbox page names no viewer".into()))?;
        if data.id != self.user_id() {
            return Err(Error::Protocol(format!(
                "the page is for user {}, the cookies for {}",
                data.id,
                self.user_id()
            )));
        }
        let viewer = Viewer {
            user_id: data.id,
            username: data.username,
            name: data.full_name,
            igid: page.non_facebook_user_id.clone().unwrap_or_default(),
        };
        let dpr = self
            .http
            .identity()
            .hint("dpr")
            .unwrap_or("1")
            .to_owned();
        let requests = PageRequests::new(
            page.clone(),
            viewer.igid.clone(),
            "0".to_owned(),
            vec![("__d".to_owned(), "www".to_owned())],
            vec![("__crn".to_owned(), crate::api::CRN.to_owned())],
            dpr,
        );
        *self.requests.lock().expect("requests lock") = Some(std::sync::Arc::new(requests));
        *self.page.lock().expect("page lock") = Some(page);
        Ok(viewer)
    }

    fn requests(&self) -> Result<std::sync::Arc<PageRequests>, Error> {
        self.requests
            .lock()
            .expect("requests lock")
            .clone()
            .ok_or_else(|| Error::Session("not connected: call connect first".into()))
    }

    /// The headers Instagram's page adds to its API calls.
    fn api_headers(&self, requests: &PageRequests, operation: Operation) -> Vec<(&'static str, String)> {
        let mut headers = vec![
            ("x-asbd-id", crate::api::ASBD_ID.to_owned()),
            ("x-csrftoken", self.http.cookie("csrftoken").unwrap_or_default()),
            ("x-root-field-name", String::new()),
        ];
        headers.retain(|(_, v)| !v.is_empty());
        for (name, value) in &requests.page().relay_headers {
            match name.to_ascii_lowercase().as_str() {
                "x-ig-app-id" => headers.push(("x-ig-app-id", value.clone())),
                "x-ig-d" => headers.push(("x-ig-d", value.clone())),
                _ => {}
            }
        }
        let _ = operation;
        headers
    }

    /// Calls a persisted query or mutation as the inbox page does.
    pub(crate) async fn graphql<V: serde::Serialize, R: serde::de::DeserializeOwned>(
        &self,
        operation: Operation,
        variables: &V,
    ) -> Result<R, Error> {
        let requests = self.requests()?;
        let endpoint = origin().join("/graphql/query").expect("graphql URL");
        let headers = self.api_headers(&requests, operation);
        let result = crate::meta::graphql::call(
            &self.http,
            &requests,
            &endpoint,
            &inbox_url(),
            operation,
            variables,
            &headers,
        )
        .await;
        self.save_cookies()?;
        result
    }

    /// A query's raw `data`, for development tools.
    pub async fn graphql_raw(
        &self,
        operation: Operation,
        variables: &serde_json::Value,
    ) -> Result<serde_json::Value, Error> {
        self.graphql(operation, variables).await
    }
}
