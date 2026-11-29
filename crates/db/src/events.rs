use chrono::{DateTime, Utc};
use domain::status::OrderStatus;
use sqlx::{PgPool, Postgres, Transaction};

use crate::error::DbError;

#[derive(Debug, Clone, Copy)]
pub struct Actor<'a> {
    pub user_id: Option<i64>,
    pub role: &'a str,
}

impl Actor<'_> {
    pub const SYSTEM: Actor<'static> = Actor {
        user_id: None,
        role: "system",
    };
}

#[derive(Debug, Clone, Copy)]
pub struct NewEvent<'a> {
    pub order_id: i64,
    pub event_type: &'a str,
    pub from: Option<OrderStatus>,
    pub to: Option<OrderStatus>,
    pub actor: Actor<'a>,
    pub description: &'a str,
}

#[derive(Debug, Clone)]
pub struct OrderEventRow {
    pub event_type: String,
    pub status_to: Option<String>,
    pub actor_role: Option<String>,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
}

pub async fn record(
    tx: &mut Transaction<'_, Postgres>,
    event: NewEvent<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO order_events (order_id, event_type, status_from, status_to, actor_user_id, actor_role, description)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
        event.order_id,
        event.event_type,
        event.from.map(OrderStatus::code),
        event.to.map(OrderStatus::code),
        event.actor.user_id,
        event.actor.role,
        event.description
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn timeline(pool: &PgPool, order_id: i64) -> Result<Vec<OrderEventRow>, DbError> {
    let rows = sqlx::query_as!(
        OrderEventRow,
        "SELECT event_type, status_to, actor_role, description, created_at
         FROM order_events WHERE order_id = $1 ORDER BY created_at, id",
        order_id
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}
