-- Verifikasi email (D36): akun yang sudah ada dan akun buatan admin, seed, atau import dianggap
-- terverifikasi lewat nilai bawaan now(). Hanya registrasi publik yang menyimpan NULL.
ALTER TABLE users ADD COLUMN email_verified_at TIMESTAMPTZ DEFAULT now();

-- Versi otentikasi: dinaikkan saat password diganti agar sesi lain otomatis keluar (D35).
ALTER TABLE users ADD COLUMN auth_version INTEGER NOT NULL DEFAULT 1;

-- Token sekali pakai untuk reset password dan verifikasi email. Hanya hash SHA-256 yang disimpan.
CREATE TABLE account_tokens (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    user_id BIGINT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    purpose TEXT NOT NULL CHECK (purpose IN ('password_reset', 'email_verification')),
    token_hash TEXT NOT NULL UNIQUE,
    expires_at TIMESTAMPTZ NOT NULL,
    used_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX account_tokens_user_purpose_idx ON account_tokens (user_id, purpose);
