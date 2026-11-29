CREATE TABLE payment_attempts (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    order_id BIGINT NOT NULL REFERENCES orders (id) ON DELETE RESTRICT,
    attempt_no INTEGER NOT NULL CHECK (attempt_no > 0),
    midtrans_order_id TEXT NOT NULL UNIQUE,
    transaction_id TEXT UNIQUE,
    payment_type TEXT NOT NULL,
    bank TEXT,
    status TEXT NOT NULL CHECK (status IN (
        'initiated', 'pending', 'settlement', 'expire', 'cancel', 'deny',
        'refund', 'chargeback', 'amount_mismatch'
    )),
    amount_idr BIGINT NOT NULL CHECK (amount_idr > 0),
    request_payload JSONB,
    response_payload JSONB,
    expires_at TIMESTAMPTZ,
    processed_at TIMESTAMPTZ,
    error_message TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (order_id, attempt_no)
);

CREATE INDEX payment_attempts_pending_idx ON payment_attempts (created_at) WHERE status = 'pending';

CREATE TRIGGER payment_attempts_set_updated_at BEFORE UPDATE ON payment_attempts
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE TABLE payments (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    order_id BIGINT NOT NULL UNIQUE REFERENCES orders (id) ON DELETE RESTRICT,
    active_attempt_id BIGINT REFERENCES payment_attempts (id) ON DELETE SET NULL,
    status TEXT NOT NULL CHECK (status IN (
        'initiated', 'pending', 'settlement', 'expire', 'cancel', 'deny',
        'refund', 'chargeback', 'amount_mismatch'
    )),
    amount_idr BIGINT NOT NULL CHECK (amount_idr > 0),
    settled_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TRIGGER payments_set_updated_at BEFORE UPDATE ON payments
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Catatan mentah setiap callback Midtrans, hanya boleh ditambah.
CREATE TABLE payment_callbacks (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    attempt_id BIGINT REFERENCES payment_attempts (id) ON DELETE RESTRICT,
    payload JSONB NOT NULL,
    signature_valid BOOLEAN NOT NULL,
    received_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX payment_callbacks_attempt_idx ON payment_callbacks (attempt_id);

CREATE TABLE escrow_holds (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    order_id BIGINT NOT NULL UNIQUE REFERENCES orders (id) ON DELETE RESTRICT,
    amount_idr BIGINT NOT NULL CHECK (amount_idr > 0),
    status TEXT NOT NULL CHECK (status IN ('hold', 'released', 'refunded', 'split')),
    held_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    released_at TIMESTAMPTZ,
    refunded_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX escrow_holds_status_idx ON escrow_holds (status);

CREATE TRIGGER escrow_holds_set_updated_at BEFORE UPDATE ON escrow_holds
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Ledger double-entry: setiap entri memindahkan amount dari debit_account ke credit_account.
-- Saldo akun = total kredit - total debit. Tabel ini hanya boleh ditambah.
CREATE TABLE wallet_ledgers (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    entry_key TEXT NOT NULL UNIQUE,
    debit_account TEXT NOT NULL,
    credit_account TEXT NOT NULL,
    amount_idr BIGINT NOT NULL CHECK (amount_idr > 0),
    ref_type TEXT NOT NULL,
    ref_id BIGINT NOT NULL,
    description TEXT,
    metadata JSONB,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (debit_account <> credit_account)
);

CREATE INDEX wallet_ledgers_debit_idx ON wallet_ledgers (debit_account, created_at);
CREATE INDEX wallet_ledgers_credit_idx ON wallet_ledgers (credit_account, created_at);
CREATE INDEX wallet_ledgers_ref_idx ON wallet_ledgers (ref_type, ref_id);
