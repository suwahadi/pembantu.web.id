use sqlx::PgPool;
use sqlx::pool::PoolConnection;
use sqlx::postgres::Postgres;

use crate::error::DbError;

#[derive(Debug)]
pub struct JobLock {
    connection: PoolConnection<Postgres>,
    key: i64,
}

impl JobLock {
    pub async fn release(mut self) -> Result<(), DbError> {
        sqlx::query!("SELECT pg_advisory_unlock($1)", self.key)
            .fetch_one(&mut *self.connection)
            .await?;
        Ok(())
    }
}

pub async fn try_lock(pool: &PgPool, key: i64) -> Result<Option<JobLock>, DbError> {
    let mut connection = pool.acquire().await?;
    let locked = sqlx::query_scalar!(r#"SELECT pg_try_advisory_lock($1) AS "locked!""#, key)
        .fetch_one(&mut *connection)
        .await?;
    Ok(locked.then_some(JobLock { connection, key }))
}
