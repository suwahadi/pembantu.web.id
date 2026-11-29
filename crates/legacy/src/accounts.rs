use std::collections::{HashMap, HashSet};

use db::import::{AgencyRecord, BankAccountRecord, BankOwner, PrimaryBankLink, UserRecord};
use domain::account::UserStatus;
use domain::bank::{ACCOUNT_NAME_MAX, ACCOUNT_NAME_MIN, ACCOUNT_NO_MAX, ACCOUNT_NO_MIN};
use domain::role::Role;
use domain::validation::{char_count, is_valid_email, is_valid_phone, normalize_phone};

use crate::issues::IssueLog;
use crate::source::{LegacyAgency, LegacyBankAccount, LegacyUser, LegacyUserRole};
use crate::time::LegacyClock;

pub const USERS: &str = "users";
pub const AGENCIES: &str = "agencies";
pub const BANK_ACCOUNTS: &str = "bank_accounts";
const PLACEHOLDER_PHONE_PREFIX: &str = "legacy-";
const USER_OWNER_SUFFIX: &str = "User";
const AGENCY_OWNER_SUFFIX: &str = "Agency";
const ACTIVE_STATUS: &str = "active";

pub fn placeholder_phone(user_id: i64) -> String {
    format!("{PLACEHOLDER_PHONE_PREFIX}{user_id}")
}

pub fn users(
    rows: &[LegacyUser],
    roles: &[LegacyUserRole],
    clock: &LegacyClock,
    issues: &mut IssueLog,
) -> Vec<UserRecord> {
    let roles_by_user = group_roles(roles, issues);
    let mut emails = HashSet::new();
    let mut phones = HashSet::new();
    rows.iter()
        .map(|row| {
            let email = checked_email(row, &mut emails, issues);
            let phone = unique_phone(row, &mut phones, issues);
            let roles = roles_by_user.get(&row.id).cloned().unwrap_or_default();
            user_record(row, email, phone, roles, clock, issues)
        })
        .collect()
}

fn user_record(
    row: &LegacyUser,
    email: String,
    phone: String,
    roles: Vec<Role>,
    clock: &LegacyClock,
    issues: &mut IssueLog,
) -> UserRecord {
    if !domain::password::is_supported_hash(&row.password) {
        issues.adjusted(
            USERS,
            row.id,
            "hash password tidak dikenali, pengguna perlu reset password",
        );
    }
    if roles.is_empty() {
        issues.adjusted(
            USERS,
            row.id,
            "tidak memiliki peran, pengguna akan diarahkan ke onboarding",
        );
    }
    let stamps = clock.stamps(row.created_at, row.updated_at);
    UserRecord {
        id: row.id,
        name: row.name.trim().to_owned(),
        email,
        phone,
        password_hash: row.password.clone(),
        address: row.address.clone(),
        status: user_status(row, issues).code().to_owned(),
        onboarded_at: (!roles.is_empty()).then_some(stamps.created_at),
        roles,
        last_login_at: clock.instant(row.last_login_at),
        stamps,
    }
}

fn user_status(row: &LegacyUser, issues: &mut IssueLog) -> UserStatus {
    if row.deleted_at.is_some() {
        issues.adjusted(
            USERS,
            row.id,
            "akun terhapus di sistem lama, diimpor sebagai nonaktif",
        );
        return UserStatus::Inactive;
    }
    if row.status == ACTIVE_STATUS {
        UserStatus::Active
    } else {
        UserStatus::Inactive
    }
}

fn group_roles(rows: &[LegacyUserRole], issues: &mut IssueLog) -> HashMap<i64, Vec<Role>> {
    let mut grouped: HashMap<i64, Vec<Role>> = HashMap::new();
    for row in rows {
        match row.role_name.trim().parse::<Role>() {
            Ok(role) => {
                let roles = grouped.entry(row.user_id).or_default();
                if !roles.contains(&role) {
                    roles.push(role);
                }
            }
            Err(_) => issues.skipped(
                "user_roles",
                row.user_id,
                format!("peran {} tidak dikenal", row.role_name),
            ),
        }
    }
    grouped
}

fn checked_email(row: &LegacyUser, seen: &mut HashSet<String>, issues: &mut IssueLog) -> String {
    let email = row.email.trim().to_lowercase();
    if !is_valid_email(&email) {
        issues.blocking(USERS, row.id, format!("email {email} tidak valid"));
    } else if !seen.insert(email.clone()) {
        issues.blocking(
            USERS,
            row.id,
            format!("email {email} dipakai lebih dari satu akun"),
        );
    }
    email
}

fn unique_phone(row: &LegacyUser, seen: &mut HashSet<String>, issues: &mut IssueLog) -> String {
    let normalized = row
        .phone
        .as_deref()
        .map(normalize_phone)
        .unwrap_or_default();
    let reason = if normalized.is_empty() {
        Some("nomor telepon kosong")
    } else if !is_valid_phone(&normalized) {
        Some("nomor telepon tidak valid")
    } else if seen.contains(&normalized) {
        Some("nomor telepon dipakai akun lain")
    } else {
        None
    };
    match reason {
        Some(reason) => {
            let placeholder = placeholder_phone(row.id);
            issues.adjusted(
                USERS,
                row.id,
                format!("{reason}, diganti sementara dengan {placeholder}"),
            );
            placeholder
        }
        None => {
            seen.insert(normalized.clone());
            normalized
        }
    }
}

pub fn agencies(
    rows: &[LegacyAgency],
    user_ids: &HashSet<i64>,
    location_ids: &HashSet<i64>,
    clock: &LegacyClock,
    issues: &mut IssueLog,
) -> Vec<AgencyRecord> {
    let mut owners = HashSet::new();
    rows.iter()
        .filter(|row| agency_importable(row, user_ids, &mut owners, issues))
        .map(|row| AgencyRecord {
            id: row.id,
            user_id: row.user_id,
            company_name: row.company_name.trim().to_owned(),
            description: row.description.clone(),
            business_license_no: row.business_license_no.clone(),
            tax_id: row.tax_id.clone(),
            phone: row.phone.clone(),
            address: row.address.clone(),
            location_id: known_location(row.location_id, location_ids),
            verification_status: row.verification_status.clone(),
            verified_at: clock.instant(row.verified_at),
            rejection_reason: row.rejection_reason.clone(),
            rating_avg: row.rating_avg.clone(),
            orders_completed_count: row.orders_completed_count.max(0),
            stamps: clock.stamps(row.created_at, row.updated_at),
        })
        .collect()
}

fn agency_importable(
    row: &LegacyAgency,
    user_ids: &HashSet<i64>,
    owners: &mut HashSet<i64>,
    issues: &mut IssueLog,
) -> bool {
    let reason = if row.deleted_at.is_some() {
        Some("agency terhapus di sistem lama")
    } else if !user_ids.contains(&row.user_id) {
        Some("pemilik agency tidak ditemukan")
    } else if owners.contains(&row.user_id) {
        Some("pengguna sudah memiliki agency lain")
    } else {
        None
    };
    match reason {
        Some(reason) => {
            issues.skipped(AGENCIES, row.id, reason);
            false
        }
        None => owners.insert(row.user_id),
    }
}

pub fn known_location(id: Option<i64>, location_ids: &HashSet<i64>) -> Option<i64> {
    id.filter(|id| location_ids.contains(id))
}

#[derive(Debug)]
pub struct Owners<'a> {
    pub user_ids: &'a HashSet<i64>,
    pub agency_ids: &'a HashSet<i64>,
}

impl Owners<'_> {
    fn resolve(&self, row: &LegacyBankAccount) -> Option<BankOwner> {
        let owner_type = row.owner_type.rsplit('\\').next().unwrap_or_default();
        match owner_type {
            USER_OWNER_SUFFIX => self
                .user_ids
                .contains(&row.owner_id)
                .then_some(BankOwner::User(row.owner_id)),
            AGENCY_OWNER_SUFFIX => self
                .agency_ids
                .contains(&row.owner_id)
                .then_some(BankOwner::Agency(row.owner_id)),
            _ => None,
        }
    }
}

pub fn bank_accounts(
    rows: &[LegacyBankAccount],
    owners: &Owners<'_>,
    clock: &LegacyClock,
    issues: &mut IssueLog,
) -> Vec<BankAccountRecord> {
    rows.iter()
        .filter_map(|row| bank_account(row, owners, clock, issues))
        .collect()
}

fn bank_account(
    row: &LegacyBankAccount,
    owners: &Owners<'_>,
    clock: &LegacyClock,
    issues: &mut IssueLog,
) -> Option<BankAccountRecord> {
    let Some(owner) = owners.resolve(row) else {
        issues.skipped(BANK_ACCOUNTS, row.id, "pemilik rekening tidak ditemukan");
        return None;
    };
    let account_no: String = row
        .account_no
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    if !(ACCOUNT_NO_MIN..=ACCOUNT_NO_MAX).contains(&account_no.len()) {
        issues.skipped(
            BANK_ACCOUNTS,
            row.id,
            "nomor rekening harus 8 sampai 30 digit",
        );
        return None;
    }
    let account_name = row.account_name.trim().to_owned();
    if !(ACCOUNT_NAME_MIN..=ACCOUNT_NAME_MAX).contains(&char_count(&account_name)) {
        issues.skipped(
            BANK_ACCOUNTS,
            row.id,
            "nama pemilik rekening harus 3 sampai 120 karakter",
        );
        return None;
    }
    Some(BankAccountRecord {
        id: row.id,
        owner,
        bank_code: row.bank_code.trim().to_uppercase(),
        bank_name: row.bank_name.trim().to_owned(),
        account_no,
        account_name,
        verified_status: row.verified_status.clone(),
        verified_at: clock.instant(row.verified_at),
        admin_note: row.admin_note.clone(),
        deleted_at: clock.instant(row.deleted_at),
        stamps: clock.stamps(row.created_at, row.updated_at),
    })
}

#[derive(Debug)]
pub struct PrimaryHints<'a> {
    pub users: &'a [LegacyUser],
    pub agencies: &'a [LegacyAgency],
    pub accounts: &'a [LegacyBankAccount],
}

pub fn primary_banks(
    imported: &[BankAccountRecord],
    hints: &PrimaryHints<'_>,
) -> Vec<PrimaryBankLink> {
    let active: HashMap<i64, BankOwner> = imported
        .iter()
        .filter(|account| account.deleted_at.is_none())
        .map(|account| (account.id, account.owner))
        .collect();
    let explicit = hints
        .users
        .iter()
        .map(|user| (BankOwner::User(user.id), user.primary_bank_account_id))
        .chain(
            hints
                .agencies
                .iter()
                .map(|agency| (BankOwner::Agency(agency.id), agency.primary_bank_account_id)),
        );
    let mut links: HashMap<BankOwner, i64> = explicit
        .filter_map(|(owner, id)| {
            id.filter(|id| active.get(id) == Some(&owner))
                .map(|id| (owner, id))
        })
        .collect();
    for account in hints.accounts.iter().filter(|account| account.is_primary) {
        if let Some(owner) = active.get(&account.id) {
            links.entry(*owner).or_insert(account.id);
        }
    }
    let mut ordered: Vec<PrimaryBankLink> = links
        .into_iter()
        .map(|(owner, bank_account_id)| PrimaryBankLink {
            owner,
            bank_account_id,
        })
        .collect();
    ordered.sort_by_key(|link| link.bank_account_id);
    ordered
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn user(id: i64, email: &str, phone: Option<&str>) -> LegacyUser {
        LegacyUser {
            id,
            name: format!("Pengguna {id}"),
            email: email.to_owned(),
            password: "$2y$12$abcdefghijklmnopqrstuuabcdefghijklmnopqrstuvwxyz01234".to_owned(),
            phone: phone.map(str::to_owned),
            address: None,
            status: ACTIVE_STATUS.to_owned(),
            primary_bank_account_id: None,
            last_login_at: None,
            created_at: None,
            updated_at: None,
            deleted_at: None,
        }
    }

    fn role(user_id: i64, name: &str) -> LegacyUserRole {
        LegacyUserRole {
            user_id,
            role_name: name.to_owned(),
        }
    }

    fn bank(id: i64, owner_type: &str, owner_id: i64, account_no: &str) -> LegacyBankAccount {
        LegacyBankAccount {
            id,
            owner_type: owner_type.to_owned(),
            owner_id,
            bank_code: "bca".to_owned(),
            bank_name: "Bank Central Asia".to_owned(),
            account_no: account_no.to_owned(),
            account_name: "Budi Santoso".to_owned(),
            verified_status: "verified".to_owned(),
            verified_at: None,
            admin_note: None,
            is_primary: true,
            created_at: None,
            updated_at: None,
            deleted_at: None,
        }
    }

    #[test]
    fn maps_users_with_roles_and_placeholder_phones() {
        let clock = LegacyClock::new(Utc::now());
        let mut issues = IssueLog::default();
        let rows = [
            user(1, " Budi@Contoh.ID ", Some("0812-3456-7890")),
            user(2, "sari@contoh.id", Some("081234567890")),
            user(3, "rina@contoh.id", None),
        ];
        let roles = [
            role(1, "agency"),
            role(1, "agency"),
            role(2, "visitor"),
            role(3, "superadmin"),
        ];
        let records = users(&rows, &roles, &clock, &mut issues);
        assert_eq!(records[0].email, "budi@contoh.id");
        assert_eq!(records[0].phone, "081234567890");
        assert_eq!(records[0].roles, vec![Role::Agency]);
        assert_eq!(records[1].phone, placeholder_phone(2));
        assert_eq!(records[2].phone, placeholder_phone(3));
        assert!(records[2].onboarded_at.is_none());
        assert!(!issues.has_blocking());
    }

    #[test]
    fn blocks_duplicate_emails() {
        let clock = LegacyClock::new(Utc::now());
        let mut issues = IssueLog::default();
        let rows = [user(1, "a@contoh.id", None), user(2, "A@contoh.id", None)];
        users(&rows, &[], &clock, &mut issues);
        assert!(issues.has_blocking());
    }

    #[test]
    fn maps_bank_owners_and_rejects_bad_numbers() {
        let clock = LegacyClock::new(Utc::now());
        let mut issues = IssueLog::default();
        let user_ids = HashSet::from([1]);
        let agency_ids = HashSet::from([7]);
        let owners = Owners {
            user_ids: &user_ids,
            agency_ids: &agency_ids,
        };
        let rows = [
            bank(1, "App\\Models\\User", 1, "123 456 7890"),
            bank(2, "App\\Models\\Agency", 7, "9876543210"),
            bank(3, "App\\Models\\Agency", 8, "9876543210"),
            bank(4, "App\\Models\\User", 1, "12"),
        ];
        let records = bank_accounts(&rows, &owners, &clock, &mut issues);
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].owner, BankOwner::User(1));
        assert_eq!(records[0].account_no, "1234567890");
        assert_eq!(records[0].bank_code, "BCA");
        assert_eq!(records[1].owner, BankOwner::Agency(7));
        let hints = PrimaryHints {
            users: &[],
            agencies: &[],
            accounts: &rows,
        };
        let links = primary_banks(&records, &hints);
        assert_eq!(links.len(), 2);
    }
}
