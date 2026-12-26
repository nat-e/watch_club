//! The app's Postgres database: the pool of connections to it, which runs the migrations, traces
//! each query and reports its connections in metrics.

use anyhow::Context;
use sqlx::{PgExecutor, PgPool, Postgres, postgres::PgPoolOptions};
use sqlx_otel::{Annotated, AnnotatedMut, PoolBuilder, QueryAnnotateExt};

/// The pool of connections to the app's database. Each query gets a span, with OpenTelemetry's
/// database conventions: name it with `.with_operation("SELECT", "users")`, from
/// `sqlx_otel::QueryAnnotateExt`.
pub type Pool = sqlx_otel::Pool<Postgres>;

/// A transaction on the app's database, from `Pool::begin`, whose queries are traced like the
/// pool's.
pub type Transaction = sqlx_otel::Transaction<'static, Postgres>;

/// The pool or a transaction, for a function that runs its query in either and still names the
/// query's span, which `sqlx::PgExecutor` can't: `.fetch_all(db.with_operation("SELECT", "users"))`.
pub trait AnnotatedExecutor<'a>: Send {
    type Annotated: PgExecutor<'a>;

    /// Returns the executor that names the span of its query after this operation and table.
    fn with_operation(self, operation: &str, table: &str) -> Self::Annotated;
}

impl<'a> AnnotatedExecutor<'a> for &'a Pool {
    type Annotated = Annotated<'a, Pool>;

    fn with_operation(self, operation: &str, table: &str) -> Self::Annotated {
        Pool::with_operation(self, operation, table)
    }
}

impl<'a> AnnotatedExecutor<'a> for &'a mut Transaction {
    type Annotated = AnnotatedMut<'a, Transaction>;

    fn with_operation(self, operation: &str, table: &str) -> Self::Annotated {
        Transaction::with_operation(self, operation, table)
    }
}

/// Starts the transaction that several reads share, so that they all see the same database: an
/// import could otherwise add or change a Media File between them, and they would disagree. It
/// can't write.
pub async fn begin_snapshot(db: &Pool) -> anyhow::Result<Transaction> {
    let mut transaction = db.begin().await.context("failed to start a transaction")?;
    sqlx::query!("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .with_operation("SET", "transaction")
        .execute(&mut transaction)
        .await
        .context("failed to take a snapshot of the database")?;
    Ok(transaction)
}

/// Connects to the app's database, runs its pending migrations, and reports the pool's connections
/// in metrics. Call it after `observability::start`, without which the spans and metrics go
/// nowhere.
pub async fn connect(url: &str) -> Result<Pool, sqlx::Error> {
    let db = PgPoolOptions::new()
        // Shared by the requests and the jobs, which hold one only while a query runs
        .max_connections(10)
        .connect(url)
        .await?;
    sqlx::migrate!().run(&db).await?;
    let options = db.connect_options();
    // The name the conventions give a pool that has none. Naming it turns on the metric of its
    // connections by state
    let name = format!(
        "{}:{}/{}",
        options.get_host(),
        options.get_port(),
        options.get_database().unwrap_or_default(),
    );
    Ok(PoolBuilder::from(db).with_pool_name(name).build())
}

/// Traces the queries of a pool that `connect` didn't open, such as a test's.
pub fn instrument(db: PgPool) -> Pool {
    PoolBuilder::from(db).build()
}
