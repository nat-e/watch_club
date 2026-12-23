//! The Instance Name: the name Users see for the Instance, which the Instance Administrator chooses.
//! It's `WatchClub` until then.

use anyhow::{Context, ensure};
use sqlx_otel::QueryAnnotateExt;
use tracing::Level;

use crate::{AppContext, db::Pool};

/// The Instance Name: 1 to 30 characters, without the spaces around it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstanceName(String);

impl InstanceName {
    /// The most characters it has, so that the texts that show it stay short
    pub const MAX_LENGTH: usize = 30;

    /// Trims the name and checks it follows the rules.
    pub fn parse(name: &str) -> Result<Self, ParseInstanceNameError> {
        let name = name.trim();
        let length = name.chars().count();
        if length == 0 {
            return Err(ParseInstanceNameError::Empty);
        }
        if length > Self::MAX_LENGTH {
            return Err(ParseInstanceNameError::TooLong {
                max: Self::MAX_LENGTH,
            });
        }
        Ok(Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The reason a text can't be the Instance Name.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ParseInstanceNameError {
    /// Nothing but spaces
    #[error("the name is empty")]
    Empty,
    #[error("the name is longer than {max} characters")]
    TooLong { max: usize },
}

/// Returns the Instance Name.
#[tracing::instrument(skip_all)]
pub async fn get(db: &Pool) -> anyhow::Result<String> {
    sqlx::query_scalar!("SELECT name FROM instance_settings")
        .with_operation("SELECT", "instance_settings")
        .fetch_one(db)
        .await
        .context("failed to read the Instance Name")
}

/// Changes the Instance Name.
#[tracing::instrument(skip_all)]
pub async fn change(context: &AppContext, name: InstanceName) -> anyhow::Result<()> {
    let updated = sqlx::query!("UPDATE instance_settings SET name = $1", name.as_str())
        .with_operation("UPDATE", "instance_settings")
        .execute(&context.db)
        .await
        .context("failed to change the Instance Name")?;
    ensure!(
        updated.rows_affected() == 1,
        "the row of instance_settings is missing"
    );

    tracing::event!(
        name: "accounts.instance_name.changed",
        Level::INFO,
        "changed the Instance Name",
    );
    Ok(())
}
