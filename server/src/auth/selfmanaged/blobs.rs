use common::auth::{caller::Caller, permission::PermissionType};
use dioxus::fullstack::headers::{Authorization, authorization::Bearer};

use crate::{auth::SelfManaged, events::operation::Operation};

struct DownloadBlobs<S> { state: S }
struct DownloadBlobsIsAuthenticated<'a> { auth: &'a SelfManaged }
struct DownloadBlobsHasPermissionTo<'a> { auth: &'a SelfManaged, user: Caller, }

impl<'a> DownloadBlobs<DownloadBlobsIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: DownloadBlobsIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<DownloadBlobs<DownloadBlobsHasPermissionTo<'a>>, anyhow::Error> {
        let Self { state: DownloadBlobsIsAuthenticated { auth } } = self;
        let user = auth.authenticate(bearer).await?;
        Ok(DownloadBlobs { state: DownloadBlobsHasPermissionTo { auth, user } })
    }
}

impl<'a> DownloadBlobs<DownloadBlobsHasPermissionTo<'a>> {
    pub async fn check_has_permission_to(self) -> Result<(), anyhow::Error> {
        let Self { state: DownloadBlobsHasPermissionTo { auth, user } } = self;
        auth.check_permission_to(&user.id, Operation::DownloadBlobs, &[PermissionType::BlobDownload].into()).await?;
        Ok(())
    }
}

impl SelfManaged {
    pub async fn authorize_download_blobs(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error> {
        DownloadBlobs::new(&self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await
    }
}
