#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    #[error(transparent)]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error("data role tidak valid di database: {0}")]
    InvalidRole(#[from] domain::role::UnknownRole),
}

pub(crate) fn violated_constraint(error: &sqlx::Error) -> Option<&str> {
    match error {
        sqlx::Error::Database(db_error) if db_error.is_unique_violation() => db_error.constraint(),
        _ => None,
    }
}
