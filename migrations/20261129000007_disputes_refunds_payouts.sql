CREATE TABLE disputes (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    order_id BIGINT NOT NULL REFERENCES orders (id) ON DELETE RESTRICT,
    opened_by_user_id BIGINT NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    status TEXT NOT NULL CHECK (status IN ('open', 'investigating', 'resolved', 'rejected')),
    complaint TEXT NOT NULL,
    decision TEXT CHECK (decision IN ('full_refund', 'full_release', 'partial')),
    refund_amount_idr BIGINT NOT NULL DEFAULT 0 CHECK (refund_amount_idr >= 0),
    release_amount_idr BIGINT NOT NULL DEFAULT 0 CHECK (release_amount_idr >= 0),
    resolution_note TEXT,
    resolved_by_user_id BIGINT REFERENCES users (id) ON DELETE SET NULL,
    resolved_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Satu order hanya boleh memiliki satu dispute aktif.
CREATE UNIQUE INDEX disputes_one_active_per_order ON disputes (order_id)
    WHERE status IN ('open', 'investigating');
CREATE INDEX disputes_status_idx ON disputes (status);

CREATE TRIGGER disputes_set_updated_at BEFORE UPDATE ON disputes
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE TABLE dispute_evidences (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    dispute_id BIGINT NOT NULL REFERENCES disputes (id) ON DELETE CASCADE,
    submitted_by_user_id BIGINT NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    file_path TEXT NOT NULL,
    mime_type TEXT NOT NULL,
    size_bytes BIGINT NOT NULL CHECK (size_bytes > 0),
    description TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE refunds (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    order_id BIGINT NOT NULL REFERENCES orders (id) ON DELETE RESTRICT,
    dispute_id BIGINT REFERENCES disputes (id) ON DELETE RESTRICT,
    payee_user_id BIGINT NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    bank_account_id BIGINT REFERENCES bank_accounts (id) ON DELETE RESTRICT,
    bank_name_snapshot TEXT,
    account_no_snapshot TEXT,
    account_name_snapshot TEXT,
    amount_idr BIGINT NOT NULL CHECK (amount_idr > 0),
    status TEXT NOT NULL CHECK (status IN ('queued', 'processing', 'paid', 'cancelled')),
    reason TEXT,
    proof_file_path TEXT,
    transfer_ref TEXT,
    paid_at TIMESTAMPTZ,
    processed_by BIGINT REFERENCES users (id) ON DELETE SET NULL,
    admin_note TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (status <> 'paid' OR (bank_account_id IS NOT NULL AND proof_file_path IS NOT NULL AND paid_at IS NOT NULL))
);

CREATE INDEX refunds_status_idx ON refunds (status);
CREATE INDEX refunds_order_idx ON refunds (order_id);

CREATE TRIGGER refunds_set_updated_at BEFORE UPDATE ON refunds
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE TABLE payouts (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    order_id BIGINT NOT NULL UNIQUE REFERENCES orders (id) ON DELETE RESTRICT,
    agency_id BIGINT NOT NULL REFERENCES agencies (id) ON DELETE RESTRICT,
    bank_account_id BIGINT REFERENCES bank_accounts (id) ON DELETE RESTRICT,
    bank_name_snapshot TEXT,
    account_no_snapshot TEXT,
    account_name_snapshot TEXT,
    amount_idr BIGINT NOT NULL CHECK (amount_idr > 0),
    status TEXT NOT NULL CHECK (status IN ('queued', 'processing', 'paid', 'failed')),
    proof_file_path TEXT,
    transfer_ref TEXT,
    paid_at TIMESTAMPTZ,
    processed_by BIGINT REFERENCES users (id) ON DELETE SET NULL,
    admin_note TEXT,
    failure_reason TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (status <> 'paid' OR (bank_account_id IS NOT NULL AND proof_file_path IS NOT NULL AND paid_at IS NOT NULL))
);

CREATE INDEX payouts_status_idx ON payouts (status);
CREATE INDEX payouts_agency_idx ON payouts (agency_id);

CREATE TRIGGER payouts_set_updated_at BEFORE UPDATE ON payouts
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE TABLE reviews (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    order_id BIGINT NOT NULL UNIQUE REFERENCES orders (id) ON DELETE RESTRICT,
    reviewer_user_id BIGINT NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    worker_id BIGINT NOT NULL REFERENCES workers (id) ON DELETE CASCADE,
    rating SMALLINT NOT NULL CHECK (rating BETWEEN 1 AND 5),
    comment TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
