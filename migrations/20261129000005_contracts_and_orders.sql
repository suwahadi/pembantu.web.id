CREATE TABLE contracts (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    contract_no TEXT NOT NULL UNIQUE,
    visitor_user_id BIGINT NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    agency_id BIGINT NOT NULL REFERENCES agencies (id) ON DELETE RESTRICT,
    worker_id BIGINT NOT NULL REFERENCES workers (id) ON DELETE RESTRICT,
    category_id BIGINT NOT NULL REFERENCES service_categories (id) ON DELETE RESTRICT,
    location_id BIGINT REFERENCES locations (id) ON DELETE RESTRICT,
    status TEXT NOT NULL DEFAULT 'draft'
        CHECK (status IN ('draft', 'signed_by_visitor', 'active', 'rejected', 'expired')),
    scheme TEXT NOT NULL CHECK (scheme IN ('hourly', 'daily', 'weekly', 'monthly')),
    start_date DATE NOT NULL,
    end_date DATE,
    work_days TEXT,
    work_hours TEXT,
    location_address TEXT NOT NULL,
    scope_of_work TEXT NOT NULL,
    overtime_rules TEXT,
    terms_conditions TEXT,
    -- Salinan skema harga, jumlah unit, harga per unit, dan biaya area saat kontrak dibuat.
    pricing_snapshot JSONB NOT NULL DEFAULT '{}'::jsonb,
    total_idr BIGINT NOT NULL DEFAULT 0 CHECK (total_idr >= 0),
    platform_fee_idr BIGINT NOT NULL DEFAULT 0 CHECK (platform_fee_idr >= 0),
    visitor_signed_at TIMESTAMPTZ,
    agency_signed_at TIMESTAMPTZ,
    rejected_reason TEXT,
    expires_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (end_date IS NULL OR end_date >= start_date)
);

CREATE INDEX contracts_agency_status_idx ON contracts (agency_id, status);
CREATE INDEX contracts_visitor_idx ON contracts (visitor_user_id, created_at);
CREATE INDEX contracts_expiry_idx ON contracts (expires_at) WHERE status IN ('draft', 'signed_by_visitor');

CREATE TRIGGER contracts_set_updated_at BEFORE UPDATE ON contracts
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE TABLE orders (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    code TEXT NOT NULL UNIQUE,
    contract_id BIGINT NOT NULL UNIQUE REFERENCES contracts (id) ON DELETE RESTRICT,
    visitor_user_id BIGINT NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    agency_id BIGINT NOT NULL REFERENCES agencies (id) ON DELETE RESTRICT,
    worker_id BIGINT NOT NULL REFERENCES workers (id) ON DELETE RESTRICT,
    category_id BIGINT NOT NULL REFERENCES service_categories (id) ON DELETE RESTRICT,
    status TEXT NOT NULL CHECK (status IN (
        'pending_payment', 'paid_escrow', 'in_progress', 'completed_by_agency', 'completed',
        'disputed', 'refund_pending', 'payout_pending', 'refunded', 'partially_refunded',
        'released', 'cancelled'
    )),
    status_before_dispute TEXT,
    start_date DATE NOT NULL,
    end_date DATE,
    subtotal_idr BIGINT NOT NULL CHECK (subtotal_idr >= 0),
    platform_fee_idr BIGINT NOT NULL DEFAULT 0 CHECK (platform_fee_idr >= 0),
    total_idr BIGINT NOT NULL CHECK (total_idr >= 0),
    currency CHAR(3) NOT NULL DEFAULT 'IDR' CHECK (currency = 'IDR'),
    notes TEXT,
    completed_by_agency_at TIMESTAMPTZ,
    completed_at TIMESTAMPTZ,
    cancelled_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (subtotal_idr + platform_fee_idr = total_idr)
);

CREATE INDEX orders_visitor_created_idx ON orders (visitor_user_id, created_at);
CREATE INDEX orders_agency_status_idx ON orders (agency_id, status);
CREATE INDEX orders_worker_status_idx ON orders (worker_id, status);
CREATE INDEX orders_status_idx ON orders (status);

CREATE TRIGGER orders_set_updated_at BEFORE UPDATE ON orders
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();
