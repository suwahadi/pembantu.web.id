use std::collections::HashSet;

use chrono::{DateTime, Utc};
use db::import::ImportBatch;

use crate::accounts::{self, Owners, PrimaryHints};
use crate::issues::IssueLog;
use crate::master;
use crate::photos::PhotoCopy;
use crate::source::Snapshot;
use crate::time::LegacyClock;
use crate::workers::{self, PhotoRequest, WorkerContext};

#[derive(Debug, Default)]
pub struct Plan {
    pub batch: ImportBatch,
    pub photos: Vec<PhotoRequest>,
    pub issues: IssueLog,
}

impl Plan {
    pub fn attach_photos(&mut self, copies: &[PhotoCopy]) {
        for copy in copies {
            if let Some(worker) = self
                .batch
                .workers
                .iter_mut()
                .find(|worker| worker.id == copy.worker_id)
            {
                worker.photo_path = Some(copy.target.clone());
            }
        }
    }
}

fn ids<T>(records: &[T], id: impl Fn(&T) -> i64) -> HashSet<i64> {
    records.iter().map(id).collect()
}

pub fn build(snapshot: &Snapshot, now: DateTime<Utc>) -> Plan {
    let clock = LegacyClock::new(now);
    let mut plan = Plan::default();
    let issues = &mut plan.issues;
    let batch = &mut plan.batch;

    batch.locations = master::locations(&snapshot.locations, &clock, issues);
    batch.categories = master::categories(&snapshot.categories, &clock);
    let location_ids = ids(&batch.locations, |record| record.id);
    let category_ids = ids(&batch.categories, |record| record.id);
    batch.skills = master::skills(&snapshot.skills, &category_ids, &clock, issues);
    let skill_ids = ids(&batch.skills, |record| record.id);

    batch.users = accounts::users(&snapshot.users, &snapshot.user_roles, &clock, issues);
    let user_ids = ids(&batch.users, |record| record.id);
    batch.agencies =
        accounts::agencies(&snapshot.agencies, &user_ids, &location_ids, &clock, issues);
    let agency_ids = ids(&batch.agencies, |record| record.id);
    let owners = Owners {
        user_ids: &user_ids,
        agency_ids: &agency_ids,
    };
    batch.bank_accounts = accounts::bank_accounts(&snapshot.bank_accounts, &owners, &clock, issues);
    let hints = PrimaryHints {
        users: &snapshot.users,
        agencies: &snapshot.agencies,
        accounts: &snapshot.bank_accounts,
    };
    batch.primary_banks = accounts::primary_banks(&batch.bank_accounts, &hints);

    let context = WorkerContext {
        agency_ids: &agency_ids,
        category_ids: &category_ids,
        location_ids: &location_ids,
        clock: &clock,
    };
    let output = workers::workers(&snapshot.workers, &context, issues);
    batch.workers = output.workers;
    plan.photos = output.photos;
    let worker_ids = ids(&batch.workers, |record| record.id);
    batch.worker_skills = workers::worker_skills(
        &snapshot.worker_skills,
        &worker_ids,
        &skill_ids,
        &clock,
        issues,
    );
    batch.pricings = workers::pricings(&snapshot.pricings, &worker_ids, &clock, issues);
    batch.areas = workers::areas(&snapshot.areas, &worker_ids, &location_ids, &clock, issues);
    let minimum = workers::min_prices(&batch.pricings);
    for worker in &mut batch.workers {
        worker.min_price_idr = minimum.get(&worker.id).copied().unwrap_or_default();
    }
    plan
}
