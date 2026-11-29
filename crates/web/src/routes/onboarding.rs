use askama::Template;
use axum::extract::State;
use axum::response::{IntoResponse, Redirect, Response};
use db::users;
use domain::role::Role;

use super::auth::home_path_for;
use crate::error::AppResult;
use crate::extract::{AnyMember, Member};
use crate::state::AppState;
use crate::views::{PageContext, render};

struct Step {
    title: &'static str,
    description: &'static str,
}

const VISITOR_STEPS: [Step; 3] = [
    Step {
        title: "Cari tenaga kerja",
        description: "Telusuri ART, babysitter, perawat lansia, tukang kebun, dan sopir dari agency terverifikasi.",
    },
    Step {
        title: "Tanda tangani kontrak",
        description: "Tentukan jadwal dan lingkup pekerjaan. Agency menyetujui kontrak sebelum Anda membayar.",
    },
    Step {
        title: "Bayar dengan aman",
        description: "Dana Anda ditahan di escrow dan baru diteruskan ke agency setelah pekerjaan selesai.",
    },
];

const AGENCY_STEPS: [Step; 3] = [
    Step {
        title: "Lengkapi profil agency",
        description: "Admin akan memverifikasi agency Anda sebelum tenaga kerja tampil di katalog.",
    },
    Step {
        title: "Tambahkan tenaga kerja",
        description: "Isi profil, skill, skema harga, dan area layanan setiap tenaga kerja.",
    },
    Step {
        title: "Tambahkan rekening bank",
        description: "Pembayaran untuk agency ditransfer ke rekening utama yang sudah terverifikasi.",
    },
];

#[derive(Template)]
#[template(path = "onboarding.html")]
struct OnboardingPage {
    ctx: PageContext,
    is_agency: bool,
    steps: &'static [Step],
}

pub async fn show(member: Member<AnyMember>) -> AppResult<Response> {
    if member.user.onboarded_at.is_some() {
        return Ok(Redirect::to(home_path_for(&member.user)).into_response());
    }
    let is_agency = member.user.roles.contains(&Role::Agency);
    let page = OnboardingPage {
        ctx: member.page("Selamat Datang").await?,
        is_agency,
        steps: if is_agency {
            &AGENCY_STEPS
        } else {
            &VISITOR_STEPS
        },
    };
    Ok(render(&page)?.into_response())
}

pub async fn complete(
    State(state): State<AppState>,
    member: Member<AnyMember>,
) -> AppResult<Redirect> {
    users::mark_onboarded(&state.pool, member.user.id).await?;
    Ok(Redirect::to(home_path_for(&member.user)))
}
