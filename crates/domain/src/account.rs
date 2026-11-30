use crate::role::Role;
use crate::validation::{FieldErrors, char_count, is_valid_email, is_valid_phone, normalize_phone};

pub const NAME_MIN: usize = 3;
pub const NAME_MAX: usize = 50;
pub const EMAIL_MAX: usize = 255;
pub const PASSWORD_MIN: usize = 8;
pub const ADDRESS_MAX: usize = 1000;

#[derive(Debug, Clone, Default)]
pub struct RegistrationInput {
    pub name: String,
    pub email: String,
    pub phone: String,
    pub password: String,
    pub password_confirmation: String,
    pub role: String,
    pub terms_accepted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registration {
    pub name: String,
    pub email: String,
    pub phone: String,
    pub password: String,
    pub role: Role,
}

#[derive(Debug, Clone, Default)]
pub struct ProfileInput {
    pub name: String,
    pub email: String,
    pub phone: String,
    pub address: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileUpdate {
    pub name: String,
    pub email: String,
    pub phone: String,
    pub address: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct PasswordChangeInput {
    pub current_password: String,
    pub new_password: String,
    pub new_password_confirmation: String,
}

impl RegistrationInput {
    pub fn validate(self) -> Result<Registration, FieldErrors> {
        let mut errors = FieldErrors::new();
        let name = check_name(&self.name, &mut errors);
        let email = check_email(&self.email, &mut errors);
        let phone = check_phone(&self.phone, &mut errors);
        check_new_password(
            "password",
            &self.password,
            &self.password_confirmation,
            &mut errors,
        );
        let role = check_role(&self.role, &mut errors);
        if !self.terms_accepted {
            errors.add("terms", "Anda harus menyetujui syarat & ketentuan");
        }
        match role {
            Some(role) => errors.into_result(Registration {
                name,
                email,
                phone,
                password: self.password,
                role,
            }),
            None => Err(errors),
        }
    }
}

impl ProfileInput {
    pub fn validate(self) -> Result<ProfileUpdate, FieldErrors> {
        let mut errors = FieldErrors::new();
        let name = check_name(&self.name, &mut errors);
        let email = check_email(&self.email, &mut errors);
        let phone = check_phone(&self.phone, &mut errors);
        let address = self.address.trim().to_owned();
        if char_count(&address) > ADDRESS_MAX {
            errors.add("address", "Alamat maksimal 1000 karakter");
        }
        errors.into_result(ProfileUpdate {
            name,
            email,
            phone,
            address: (!address.is_empty()).then_some(address),
        })
    }
}

#[derive(Debug, Clone, Default)]
pub struct PasswordResetInput {
    pub password: String,
    pub password_confirmation: String,
}

impl PasswordResetInput {
    pub fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::new();
        check_new_password(
            "password",
            &self.password,
            &self.password_confirmation,
            &mut errors,
        );
        errors.into_result(())
    }
}

impl PasswordChangeInput {
    pub fn validate(&self) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::new();
        if self.current_password.is_empty() {
            errors.add("current_password", "Kata sandi saat ini wajib diisi");
        }
        check_new_password(
            "new_password",
            &self.new_password,
            &self.new_password_confirmation,
            &mut errors,
        );
        errors.into_result(())
    }
}

fn check_name(raw: &str, errors: &mut FieldErrors) -> String {
    let name = raw.trim().to_owned();
    let length = char_count(&name);
    if name.is_empty() {
        errors.add("name", "Nama lengkap wajib diisi");
    } else if length < NAME_MIN {
        errors.add("name", "Nama minimal 3 karakter");
    } else if length > NAME_MAX {
        errors.add("name", "Nama maksimal 50 karakter");
    }
    name
}

fn check_email(raw: &str, errors: &mut FieldErrors) -> String {
    let email = raw.trim().to_lowercase();
    if email.is_empty() {
        errors.add("email", "Alamat email wajib diisi");
    } else if email.len() > EMAIL_MAX || !is_valid_email(&email) {
        errors.add("email", "Format email tidak valid");
    }
    email
}

fn check_phone(raw: &str, errors: &mut FieldErrors) -> String {
    let phone = normalize_phone(raw.trim());
    if phone.is_empty() {
        errors.add("phone", "Nomor telepon wajib diisi");
    } else if !is_valid_phone(&phone) {
        errors.add("phone", "Nomor telepon harus 10 sampai 15 digit angka");
    }
    phone
}

fn check_new_password(
    field: &'static str,
    password: &str,
    confirmation: &str,
    errors: &mut FieldErrors,
) {
    if password.is_empty() {
        errors.add(field, "Kata sandi wajib diisi");
    } else if char_count(password) < PASSWORD_MIN {
        errors.add(field, "Kata sandi minimal 8 karakter");
    } else if password != confirmation {
        errors.add(field, "Konfirmasi kata sandi tidak cocok");
    }
}

fn check_role(raw: &str, errors: &mut FieldErrors) -> Option<Role> {
    match raw.parse::<Role>() {
        Ok(role) if role.is_self_registrable() => Some(role),
        _ => {
            errors.add("role", "Pilih jenis akun Anda");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_registration() -> RegistrationInput {
        RegistrationInput {
            name: "  Budi Santoso ".into(),
            email: "Budi@Contoh.ID".into(),
            phone: "0812-3456-7890".into(),
            password: "rahasia123".into(),
            password_confirmation: "rahasia123".into(),
            role: "visitor".into(),
            terms_accepted: true,
        }
    }

    #[test]
    fn accepts_and_normalizes_valid_registration() {
        let result = valid_registration().validate();
        assert_eq!(
            result,
            Ok(Registration {
                name: "Budi Santoso".into(),
                email: "budi@contoh.id".into(),
                phone: "081234567890".into(),
                password: "rahasia123".into(),
                role: Role::Visitor,
            })
        );
    }

    #[test]
    fn rejects_admin_self_registration() {
        let input = RegistrationInput {
            role: "admin".into(),
            ..valid_registration()
        };
        let errors = input.validate().err().unwrap_or_default();
        assert_eq!(errors.get("role"), Some("Pilih jenis akun Anda"));
    }

    #[test]
    fn reports_every_invalid_field() {
        let errors = RegistrationInput::default()
            .validate()
            .err()
            .unwrap_or_default();
        for field in ["name", "email", "phone", "password", "role", "terms"] {
            assert!(errors.get(field).is_some(), "field {field} harus error");
        }
    }

    #[test]
    fn rejects_mismatched_confirmation() {
        let input = RegistrationInput {
            password_confirmation: "berbeda123".into(),
            ..valid_registration()
        };
        let errors = input.validate().err().unwrap_or_default();
        assert_eq!(
            errors.get("password"),
            Some("Konfirmasi kata sandi tidak cocok")
        );
    }

    #[test]
    fn empty_address_becomes_none() {
        let profile = ProfileInput {
            name: "Siti".into(),
            email: "siti@contoh.id".into(),
            phone: "081234567890".into(),
            address: "   ".into(),
        }
        .validate();
        assert_eq!(profile.map(|p| p.address), Ok(None));
    }

    #[test]
    fn password_change_requires_current_password() {
        let input = PasswordChangeInput {
            current_password: String::new(),
            new_password: "barubaru1".into(),
            new_password_confirmation: "barubaru1".into(),
        };
        let errors = input.validate().err().unwrap_or_default();
        assert!(errors.get("current_password").is_some());
        assert!(errors.get("new_password").is_none());
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserStatus {
    Active,
    Inactive,
}

impl UserStatus {
    pub fn code(self) -> &'static str {
        match self {
            UserStatus::Active => "active",
            UserStatus::Inactive => "inactive",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            UserStatus::Active => "Aktif",
            UserStatus::Inactive => "Nonaktif",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "active" => Some(UserStatus::Active),
            "inactive" => Some(UserStatus::Inactive),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AdminUserInput {
    pub name: String,
    pub email: String,
    pub phone: String,
    pub password: String,
    pub roles: Vec<String>,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminUserDraft {
    pub name: String,
    pub email: String,
    pub phone: String,
    pub password: Option<String>,
    pub roles: Vec<Role>,
    pub status: UserStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminUserMode {
    Create,
    Edit { editing_self: bool },
}

impl AdminUserInput {
    pub fn validate(&self, mode: AdminUserMode) -> Result<AdminUserDraft, FieldErrors> {
        let mut errors = FieldErrors::new();
        let name = check_name(&self.name, &mut errors);
        let email = check_email(&self.email, &mut errors);
        let phone = check_phone(&self.phone, &mut errors);
        let password = match (mode, self.password.is_empty()) {
            (AdminUserMode::Edit { .. }, true) => None,
            _ => {
                if char_count(&self.password) < PASSWORD_MIN {
                    errors.add("password", "Kata sandi minimal 8 karakter");
                }
                Some(self.password.clone())
            }
        };
        let mut roles: Vec<Role> = self
            .roles
            .iter()
            .filter_map(|code| code.parse().ok())
            .collect();
        roles.sort();
        roles.dedup();
        if roles.is_empty() {
            errors.add("roles", "Pilih minimal satu peran");
        }
        let status = UserStatus::from_code(&self.status).unwrap_or(UserStatus::Active);
        if let AdminUserMode::Edit { editing_self: true } = mode {
            if !roles.contains(&Role::Admin) {
                errors.add(
                    "roles",
                    "Anda tidak dapat mencabut peran admin dari akun sendiri",
                );
            }
            if status == UserStatus::Inactive {
                errors.add("status", "Anda tidak dapat menonaktifkan akun sendiri");
            }
        }
        errors.into_result(AdminUserDraft {
            name,
            email,
            phone,
            password,
            roles,
            status,
        })
    }
}

#[cfg(test)]
mod admin_tests {
    use super::*;

    fn input() -> AdminUserInput {
        AdminUserInput {
            name: "Sari Dewi".into(),
            email: "sari@contoh.id".into(),
            phone: "081234567890".into(),
            password: String::new(),
            roles: vec![
                "visitor".into(),
                "agency".into(),
                "agency".into(),
                "bogus".into(),
            ],
            status: "active".into(),
        }
    }

    #[test]
    fn create_requires_password() {
        assert!(input().validate(AdminUserMode::Create).is_err());
        let draft = input().validate(AdminUserMode::Edit {
            editing_self: false,
        });
        assert_eq!(
            draft.map(|d| d.roles),
            Ok(vec![Role::Agency, Role::Visitor])
        );
    }

    #[test]
    fn admin_cannot_lock_themselves_out() {
        let mut own = input();
        own.status = "inactive".into();
        let errors = own
            .validate(AdminUserMode::Edit { editing_self: true })
            .err()
            .unwrap_or_default();
        assert!(errors.get("roles").is_some());
        assert!(errors.get("status").is_some());
    }
}
