//! The client of the Automation Apps' APIs, which have the same calls to set up a Source, and
//! Chaptarr's metadata profiles. It calls the app as told: `test_connection` decides what its
//! failures mean.

use secrecy::SecretString;
use serde::Deserialize;

use super::{MetadataProfile, QualityProfile, ServarrAppKind};
use crate::api_client::{ApiClient, ApiCredentials, ApiCredentialsError, ApiUrl, HttpClient};

/// A client of the API of an Automation App.
#[derive(Debug)]
pub(super) struct ServarrClient {
    api: ApiClient,
}

impl ServarrClient {
    /// Returns a client of the API of `app` at `url`, the app's address, which calls it with the
    /// API key. Makes no call.
    pub(super) fn new(
        http_client: &HttpClient,
        app: ServarrAppKind,
        url: &ApiUrl,
        api_key: &SecretString,
    ) -> Result<Self, ApiCredentialsError> {
        let credentials = ApiCredentials::api_key(api_key)?;

        Ok(Self {
            api: ApiClient::new(http_client, url.join(app.api_path()), credentials),
        })
    }

    /// Returns the app's name and version, as it gives them.
    pub(super) async fn fetch_status(&self) -> Result<SystemStatus, reqwest::Error> {
        self.api.get_required("/system/status", &[], &[]).await
    }

    /// Returns the app's quality profiles.
    pub(super) async fn list_quality_profiles(
        &self,
    ) -> Result<Vec<QualityProfile>, reqwest::Error> {
        self.api.get_required("/qualityprofile", &[], &[]).await
    }

    /// Returns Chaptarr's metadata profiles, which the other apps don't have.
    pub(super) async fn list_metadata_profiles(
        &self,
    ) -> Result<Vec<MetadataProfile>, reqwest::Error> {
        self.api.get_required("/metadataprofile", &[], &[]).await
    }

    /// Returns the paths of the app's root folders, as it sees them, such as `/movies`.
    pub(super) async fn list_root_folders(&self) -> Result<Vec<String>, reqwest::Error> {
        let root_folders: Vec<RootFolder> = self.api.get_required("/rootfolder", &[], &[]).await?;
        Ok(root_folders.into_iter().map(|folder| folder.path).collect())
    }
}

/// An app's description of itself, from `GET /system/status`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SystemStatus {
    /// Such as `Radarr`
    pub app_name: String,
    /// Such as `6.2.1.10461`
    pub version: String,
}

/// A folder an app downloads Content to, from `GET /rootfolder`.
#[derive(Deserialize)]
struct RootFolder {
    path: String,
}
