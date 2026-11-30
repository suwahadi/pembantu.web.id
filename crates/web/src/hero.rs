use db::catalog::WorkerCard;

use crate::settings::{HERO_CARD_SLOTS, HeroCard};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Polaroid {
    pub photo: Option<String>,
    pub name: String,
    pub rating: Option<String>,
    pub initial: String,
}

impl Polaroid {
    fn from_card(card: &HeroCard) -> Self {
        Self {
            photo: card.photo.clone(),
            name: card.name.clone(),
            rating: card.rating.clone(),
            initial: domain::worker::name_initials(&card.name),
        }
    }

    fn from_worker(worker: &WorkerCard) -> Self {
        Self {
            photo: worker.photo_path.clone(),
            name: worker.name.clone(),
            rating: Some(worker.rating_text()),
            initial: domain::worker::name_initials(&worker.name),
        }
    }
}

pub fn polaroids(
    cards: &[Option<HeroCard>; HERO_CARD_SLOTS],
    featured: &[WorkerCard],
) -> Vec<Polaroid> {
    let mut workers = featured.iter();
    cards
        .iter()
        .filter_map(|card| match card {
            Some(card) => Some(Polaroid::from_card(card)),
            None => workers.next().map(Polaroid::from_worker),
        })
        .collect()
}
