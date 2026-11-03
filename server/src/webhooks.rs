use std::{path::PathBuf, sync::Arc, time::Duration};

use anyhow::anyhow;
use common::{PVCS_ROOT_DIR, auth::user::User, db::{branch::BranchId, commit::{Commit, CommitId}, user::UserId}, random_alphanumeric};
use dioxus::prelude::*;
use hmac::{Hmac, Mac};
use reqwest::{Client, header::CONTENT_TYPE, redirect::Policy};
use serde::Serialize;
use sha2::Sha256;
use tokio::{io::AsyncWriteExt, sync::{RwLock, mpsc}};
use url::Url;
use uuid::Uuid;

use crate::{api::protected::webhooks::{WebhookEventUrl, WebhookUrls}, serverstate::ServerWebhooks};

const WEBHOOKS_DIR: &str = "webhooks";
const WEBHOOK_SECRET_PATH: &str = "webhook.secret";
const SECRET_LENGTH: usize = 64;

const QUEUE_SIZE: usize = 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_DELIVERY_ATTEMPTS: u32 = 5;
const FIRST_RETRY_DELAY: Duration = Duration::from_secs(1);

const DELIVERY_HEADER: &str = "X-PVCS-Delivery";
const TIMESTAMP_HEADER: &str = "X-PVCS-Timestamp";
const SIGNATURE_HEADER: &str = "X-PVCS-Signature";

const EVENT_PATHS: [&str; 6] = [
    "webhook/commit/created",
    "webhook/commit/message-edited",
    "webhook/commit/deleted",
    "webhook/branch/created",
    "webhook/branch/renamed",
    "webhook/branch/deleted",
];

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub(crate) enum WebhookEvent {
    CommitCreated {
        commit_id: CommitId,
        message: String,
        branch_id: BranchId,
        branch_name: String,
        parent_commit_id: Option<CommitId>,
        merge_from_commit_id: Option<CommitId>,
    },
    CommitMessageEdited { commit_id: CommitId, message: String },
    CommitDeleted { commit_id: CommitId },
    BranchCreated { branch_id: BranchId, branch_name: String },
    BranchRenamed { branch_id: BranchId, branch_name: String },
    BranchDeleted { branch_id: BranchId, branch_name: Option<String> },
}

impl WebhookEvent {
    fn path(&self) -> &'static str {
        match self {
            WebhookEvent::CommitCreated { .. } => "webhook/commit/created",
            WebhookEvent::CommitMessageEdited { .. } => "webhook/commit/message-edited",
            WebhookEvent::CommitDeleted { .. } => "webhook/commit/deleted",
            WebhookEvent::BranchCreated { .. } => "webhook/branch/created",
            WebhookEvent::BranchRenamed { .. } => "webhook/branch/renamed",
            WebhookEvent::BranchDeleted { .. } => "webhook/branch/deleted",
        }
    }
}

#[derive(Serialize)]
struct WebhookActor<'a> {
    id: UserId,
    email: &'a str,
}

#[derive(Serialize)]
struct WebhookPayload<'a> {
    id: Uuid,
    time: jiff::Timestamp,
    actor: WebhookActor<'a>,
    data: &'a WebhookEvent,
}

struct WebhookDelivery {
    id: Uuid,
    path: &'static str,
    body: Vec<u8>,
}

pub(crate) struct Webhooks {
    url: Url,
    secret: Arc<RwLock<String>>,
    secret_path: PathBuf,
    queue: mpsc::Sender<WebhookDelivery>,
}

impl Webhooks {
    pub(crate) async fn new(current_dir: &PathBuf, url: Url) -> Result<ServerWebhooks, anyhow::Error> {
        let secret_path = Self::secret_path(current_dir);
        let secret = Arc::new(RwLock::new(Self::open_secret(&secret_path).await?));

        if !matches!(url.scheme(), "http" | "https") {
            return Err(anyhow!("BASE_URL must be an http or https URL"));
        }
        info!("Webhooks: sending to {}", url.host_str().unwrap_or_default());

        let client = Client::builder().timeout(REQUEST_TIMEOUT).redirect(Policy::none()).build()?;
        let (queue, receiver) = mpsc::channel(QUEUE_SIZE);
        tokio::spawn(deliver_queued(client, url.clone(), secret.clone(), receiver));

        Ok(Arc::new(Self { url, secret, secret_path, queue }))
    }

    pub(crate) fn urls(&self) -> Result<WebhookUrls, anyhow::Error> {
        let mut events = vec![];
        for path in EVENT_PATHS {
            events.push(WebhookEventUrl { path: path.to_string(), url: event_url(&self.url, path)?.to_string() });
        }

        Ok(WebhookUrls { base: self.url.to_string(), events })
    }

    pub(crate) async fn rotate_secret(&self) -> Result<String, anyhow::Error> {
        let mut secret = self.secret.write().await;
        let new_secret = random_alphanumeric(SECRET_LENGTH);
        Self::write_secret(&self.secret_path, &new_secret).await?;
        *secret = new_secret.clone();
        info!("Webhook secret rotated");
        Ok(new_secret)
    }

    pub(crate) fn send(&self, actor: &User, event: WebhookEvent) {
        let id = Uuid::now_v7();
        let body = serde_json::to_vec(&WebhookPayload {
            id,
            time: jiff::Timestamp::now(),
            actor: WebhookActor { id: actor.id, email: &actor.email },
            data: &event,
        });
        let body = match body {
            Ok(body) => body,
            Err(err) => {
                error!("Could not serialize the {} webhook: {err}", event.path());
                return;
            },
        };

        if self.queue.try_send(WebhookDelivery { id, path: event.path(), body }).is_err() {
            warn!("Webhook queue is full, dropping {} delivery {id}", event.path());
        }
    }

    pub(crate) async fn send_commit_created(&self, db: &mut dyn toasty::Executor, actor: &User, commit_id: CommitId) {
        match commit_created_event(db, commit_id).await {
            Ok(event) => self.send(actor, event),
            Err(err) => error!("Could not build the webhook/commit/created webhook for commit {commit_id}: {err}"),
        }
    }

    pub(crate) async fn send_branch_created(&self, db: &mut dyn toasty::Executor, actor: &User, branch_id: BranchId) {
        match branch_id.get_full_branch_name(db).await {
            Ok(branch_name) => self.send(actor, WebhookEvent::BranchCreated { branch_id, branch_name }),
            Err(err) => error!("Could not build the webhook/branch/created webhook: {err}"),
        }
    }

    pub(crate) async fn send_branch_renamed(&self, db: &mut dyn toasty::Executor, actor: &User, branch_id: BranchId) {
        match branch_id.get_full_branch_name(db).await {
            Ok(branch_name) => self.send(actor, WebhookEvent::BranchRenamed { branch_id, branch_name }),
            Err(err) => error!("Could not build the webhook/branch/renamed webhook: {err}"),
        }
    }

    async fn open_secret(secret_path: &PathBuf) -> Result<String, anyhow::Error> {
        if !tokio::fs::try_exists(secret_path).await? {
            if let Some(parent) = secret_path.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            Self::write_secret(secret_path, &random_alphanumeric(SECRET_LENGTH)).await?;
        }

        Ok(tokio::fs::read_to_string(secret_path).await?)
    }

    async fn write_secret(secret_path: &PathBuf, secret: &str) -> Result<(), anyhow::Error> {
        let temp_path = secret_path.with_extension("tmp");

        let mut options = tokio::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        options.mode(0o600);

        let mut file = options.open(&temp_path).await?;
        file.write_all(secret.as_bytes()).await?;
        file.sync_all().await?;

        Ok(tokio::fs::rename(&temp_path, secret_path).await?)
    }

    fn secret_path(current_dir: &PathBuf) -> PathBuf {
        current_dir.join(PVCS_ROOT_DIR).join(WEBHOOKS_DIR).join(WEBHOOK_SECRET_PATH)
    }
}

async fn commit_created_event(db: &mut dyn toasty::Executor, commit_id: CommitId) -> Result<WebhookEvent, anyhow::Error> {
    let Some(commit) = Commit::filter_by_commit_id(&commit_id).first().exec(db).await? else {
        return Err(anyhow!("Commit does not exist"));
    };
    let Some(branch) = CommitId::get_branch(db, &commit_id).await? else {
        return Err(anyhow!("Commit has no branch"));
    };

    Ok(WebhookEvent::CommitCreated {
        commit_id,
        message: commit.message,
        branch_id: branch.branch_id,
        branch_name: branch.branch_id.get_full_branch_name(db).await?,
        parent_commit_id: commit.parent_commit_id,
        merge_from_commit_id: commit.merge_from_commit_id,
    })
}

async fn deliver_queued(client: Client, url: Url, secret: Arc<RwLock<String>>, mut queue: mpsc::Receiver<WebhookDelivery>) {
    while let Some(delivery) = queue.recv().await {
        let mut retry_delay = FIRST_RETRY_DELAY;

        for attempt in 1..=MAX_DELIVERY_ATTEMPTS {
            let Err(err) = deliver(&client, &url, &secret, &delivery).await else { break; };

            if attempt == MAX_DELIVERY_ATTEMPTS {
                error!("Giving up on {} webhook delivery {} after {attempt} attempts: {err:#}", delivery.path, delivery.id);
                break;
            }

            warn!("{} webhook delivery {} failed on attempt {attempt}: {err:#}", delivery.path, delivery.id);
            tokio::time::sleep(retry_delay).await;
            retry_delay *= 2;
        }
    }
}

async fn deliver(client: &Client, url: &Url, secret: &RwLock<String>, delivery: &WebhookDelivery) -> Result<(), anyhow::Error> {
    let timestamp = jiff::Timestamp::now().as_second();
    let signature = sign(&*secret.read().await, timestamp, delivery.path, &delivery.body);

    // Webhook URLs often carry a token of their own, so it's kept out of the logged error
    let response = client.post(event_url(url, delivery.path)?)
        .header(CONTENT_TYPE, "application/json")
        .header(DELIVERY_HEADER, delivery.id.to_string())
        .header(TIMESTAMP_HEADER, timestamp)
        .header(SIGNATURE_HEADER, signature)
        .body(delivery.body.clone())
        .send().await
        .map_err(|err| anyhow!(err.without_url()))?;

    match response.status().is_success() {
        true => Ok(()),
        false => Err(anyhow!("Receiver responded {}", response.status())),
    }
}

fn event_url(url: &Url, path: &str) -> Result<Url, anyhow::Error> {
    let mut event_url = url.clone();
    event_url.path_segments_mut()
        .map_err(|_| anyhow!("BASE_URL cannot have an event's path added to it"))?
        .pop_if_empty()
        .extend(path.split('/'));

    Ok(event_url)
}

fn sign(secret: &str, timestamp: i64, path: &str, body: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC accepts a key of any length");
    mac.update(timestamp.to_string().as_bytes());
    mac.update(b".");
    mac.update(path.as_bytes());
    mac.update(b".");
    mac.update(body);

    format!("sha256={}", hex::encode(mac.finalize().into_bytes()))
}
