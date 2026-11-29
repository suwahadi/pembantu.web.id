use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Role {
    Admin,
    Agency,
    Visitor,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("role tidak dikenal: {0}")]
pub struct UnknownRole(pub String);

impl Role {
    pub const ALL: [Role; 3] = [Role::Admin, Role::Agency, Role::Visitor];

    pub fn code(self) -> &'static str {
        match self {
            Role::Admin => "admin",
            Role::Agency => "agency",
            Role::Visitor => "visitor",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Role::Admin => "Admin",
            Role::Agency => "Agency",
            Role::Visitor => "Pengunjung",
        }
    }

    pub fn home_path(self) -> &'static str {
        match self {
            Role::Admin => "/admin",
            Role::Agency => "/agency",
            Role::Visitor => "/pesanan",
        }
    }

    pub fn is_self_registrable(self) -> bool {
        matches!(self, Role::Agency | Role::Visitor)
    }
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl FromStr for Role {
    type Err = UnknownRole;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Role::ALL
            .into_iter()
            .find(|role| role.code() == value)
            .ok_or_else(|| UnknownRole(value.to_owned()))
    }
}

pub fn primary_role(roles: &[Role]) -> Option<Role> {
    roles.iter().copied().min()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_role_code() {
        for role in Role::ALL {
            assert_eq!(role.code().parse::<Role>(), Ok(role));
        }
    }

    #[test]
    fn rejects_unknown_code() {
        assert!("ADMIN".parse::<Role>().is_err());
    }

    #[test]
    fn admin_is_primary_over_other_roles() {
        assert_eq!(
            primary_role(&[Role::Visitor, Role::Admin]),
            Some(Role::Admin)
        );
        assert_eq!(primary_role(&[]), None);
    }

    #[test]
    fn only_agency_and_visitor_can_self_register() {
        assert!(!Role::Admin.is_self_registrable());
        assert!(Role::Agency.is_self_registrable());
        assert!(Role::Visitor.is_self_registrable());
    }
}
