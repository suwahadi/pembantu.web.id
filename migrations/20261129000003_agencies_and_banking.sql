CREATE TABLE agencies (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    user_id BIGINT NOT NULL UNIQUE REFERENCES users (id) ON DELETE RESTRICT,
    company_name TEXT NOT NULL,
    description TEXT,
    business_license_no TEXT,
    tax_id TEXT,
    phone TEXT,
    address TEXT,
    location_id BIGINT REFERENCES locations (id) ON DELETE SET NULL,
    primary_bank_account_id BIGINT,
    verification_status TEXT NOT NULL DEFAULT 'unverified'
        CHECK (verification_status IN ('unverified', 'verified', 'rejected')),
    verified_at TIMESTAMPTZ,
    verified_by BIGINT REFERENCES users (id) ON DELETE SET NULL,
    rejection_reason TEXT,
    rating_avg NUMERIC(3, 2),
    orders_completed_count INTEGER NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX agencies_verification_status_idx ON agencies (verification_status);

CREATE TRIGGER agencies_set_updated_at BEFORE UPDATE ON agencies
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Rekening dimiliki tepat satu pihak: user (visitor) atau agency.
CREATE TABLE bank_accounts (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    user_id BIGINT REFERENCES users (id) ON DELETE RESTRICT,
    agency_id BIGINT REFERENCES agencies (id) ON DELETE RESTRICT,
    bank_code TEXT NOT NULL,
    bank_name TEXT NOT NULL,
    account_no TEXT NOT NULL CHECK (account_no ~ '^[0-9]{8,30}$'),
    account_name TEXT NOT NULL CHECK (char_length(account_name) BETWEEN 3 AND 120),
    verified_status TEXT NOT NULL DEFAULT 'unverified'
        CHECK (verified_status IN ('unverified', 'verified', 'rejected')),
    verified_at TIMESTAMPTZ,
    verified_by BIGINT REFERENCES users (id) ON DELETE SET NULL,
    admin_note TEXT,
    deleted_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK ((user_id IS NULL) <> (agency_id IS NULL))
);

CREATE INDEX bank_accounts_user_id_idx ON bank_accounts (user_id) WHERE user_id IS NOT NULL;
CREATE INDEX bank_accounts_agency_id_idx ON bank_accounts (agency_id) WHERE agency_id IS NOT NULL;

CREATE TRIGGER bank_accounts_set_updated_at BEFORE UPDATE ON bank_accounts
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

ALTER TABLE users
    ADD CONSTRAINT users_primary_bank_account_fk
    FOREIGN KEY (primary_bank_account_id) REFERENCES bank_accounts (id) ON DELETE SET NULL;

ALTER TABLE agencies
    ADD CONSTRAINT agencies_primary_bank_account_fk
    FOREIGN KEY (primary_bank_account_id) REFERENCES bank_accounts (id) ON DELETE SET NULL;
