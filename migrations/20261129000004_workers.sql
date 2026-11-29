CREATE TABLE workers (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    public_id TEXT NOT NULL UNIQUE,
    agency_id BIGINT NOT NULL REFERENCES agencies (id) ON DELETE RESTRICT,
    category_id BIGINT NOT NULL REFERENCES service_categories (id) ON DELETE RESTRICT,
    location_id BIGINT REFERENCES locations (id) ON DELETE SET NULL,
    name TEXT NOT NULL,
    gender TEXT CHECK (gender IN ('male', 'female')),
    birth_date DATE,
    photo_path TEXT,
    bio TEXT,
    experience_years INTEGER NOT NULL DEFAULT 0 CHECK (experience_years >= 0),
    is_available BOOLEAN NOT NULL DEFAULT TRUE,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    verification_status TEXT NOT NULL DEFAULT 'unverified'
        CHECK (verification_status IN ('unverified', 'verified', 'rejected')),
    verified_at TIMESTAMPTZ,
    verified_by BIGINT REFERENCES users (id) ON DELETE SET NULL,
    rejection_reason TEXT,
    rating NUMERIC(3, 2) NOT NULL DEFAULT 0,
    total_reviews INTEGER NOT NULL DEFAULT 0,
    total_completed_orders INTEGER NOT NULL DEFAULT 0,
    -- Cache harga termurah dari worker_service_pricings aktif, diperbarui saat harga berubah.
    min_price_idr BIGINT NOT NULL DEFAULT 0 CHECK (min_price_idr >= 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX workers_agency_id_idx ON workers (agency_id);
CREATE INDEX workers_catalog_idx ON workers (category_id, location_id)
    WHERE is_active AND is_available AND verification_status = 'verified';

CREATE TRIGGER workers_set_updated_at BEFORE UPDATE ON workers
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE TABLE worker_documents (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    worker_id BIGINT NOT NULL REFERENCES workers (id) ON DELETE CASCADE,
    document_type TEXT NOT NULL,
    document_no TEXT NOT NULL,
    file_path TEXT NOT NULL,
    issued_at DATE,
    expired_at DATE,
    verification_status TEXT NOT NULL DEFAULT 'unverified'
        CHECK (verification_status IN ('unverified', 'verified', 'rejected')),
    verified_at TIMESTAMPTZ,
    rejection_reason TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TRIGGER worker_documents_set_updated_at BEFORE UPDATE ON worker_documents
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE TABLE worker_skills (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    worker_id BIGINT NOT NULL REFERENCES workers (id) ON DELETE CASCADE,
    skill_id BIGINT NOT NULL REFERENCES service_skills (id) ON DELETE CASCADE,
    is_primary BOOLEAN NOT NULL DEFAULT FALSE,
    sort_order INTEGER NOT NULL DEFAULT 0,
    proficiency_level TEXT NOT NULL DEFAULT 'basic'
        CHECK (proficiency_level IN ('basic', 'intermediate', 'advanced', 'expert')),
    experience_years INTEGER NOT NULL DEFAULT 0 CHECK (experience_years >= 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (worker_id, skill_id)
);

CREATE TABLE worker_service_pricings (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    worker_id BIGINT NOT NULL REFERENCES workers (id) ON DELETE CASCADE,
    pricing_type TEXT NOT NULL CHECK (pricing_type IN ('hourly', 'daily', 'weekly', 'monthly')),
    price_idr BIGINT NOT NULL CHECK (price_idr > 0),
    min_order_amount_idr BIGINT NOT NULL DEFAULT 0 CHECK (min_order_amount_idr >= 0),
    min_duration INTEGER CHECK (min_duration > 0),
    max_duration INTEGER CHECK (max_duration > 0),
    description TEXT,
    is_default BOOLEAN NOT NULL DEFAULT FALSE,
    sort_order INTEGER NOT NULL DEFAULT 0,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    effective_date DATE,
    expiry_date DATE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX worker_service_pricings_worker_idx ON worker_service_pricings (worker_id, pricing_type)
    WHERE is_active;

CREATE TRIGGER worker_service_pricings_set_updated_at BEFORE UPDATE ON worker_service_pricings
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE TABLE worker_service_areas (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    worker_id BIGINT NOT NULL REFERENCES workers (id) ON DELETE CASCADE,
    location_id BIGINT NOT NULL REFERENCES locations (id) ON DELETE CASCADE,
    is_primary BOOLEAN NOT NULL DEFAULT FALSE,
    radius_km INTEGER NOT NULL DEFAULT 5 CHECK (radius_km >= 0),
    additional_fee_idr BIGINT NOT NULL DEFAULT 0 CHECK (additional_fee_idr >= 0),
    notes TEXT,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (worker_id, location_id)
);

CREATE INDEX worker_service_areas_location_idx ON worker_service_areas (location_id) WHERE is_active;

CREATE TRIGGER worker_service_areas_set_updated_at BEFORE UPDATE ON worker_service_areas
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();
