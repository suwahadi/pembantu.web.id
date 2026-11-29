#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    #[error(transparent)]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error("data role tidak valid di database: {0}")]
    InvalidRole(#[from] domain::role::UnknownRole),
    #[error("data tidak valid di database: {0}")]
    InvalidData(String),
}

pub(crate) fn violated_constraint(error: &sqlx::Error) -> Option<&str> {
    match error {
        sqlx::Error::Database(db_error) if db_error.is_unique_violation() => db_error.constraint(),
        _ => None,
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ActionError {
    #[error("data tidak ditemukan")]
    NotFound,
    #[error("{0}")]
    Rule(String),
    #[error(transparent)]
    Db(#[from] DbError),
}

impl From<sqlx::Error> for ActionError {
    fn from(error: sqlx::Error) -> Self {
        Self::Db(DbError::Sqlx(error))
    }
}

impl From<domain::verification::VerificationError> for ActionError {
    fn from(error: domain::verification::VerificationError) -> Self {
        Self::Rule(error.to_string())
    }
}
