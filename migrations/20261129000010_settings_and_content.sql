-- Pengaturan global yang dikelola admin. Nilai rahasia disimpan terenkripsi (AES-256-GCM)
-- dalam format teks "v1:<base64 nonce+ciphertext>".
CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    is_secret BOOLEAN NOT NULL DEFAULT FALSE,
    updated_by BIGINT REFERENCES users (id) ON DELETE SET NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Halaman statis. Halaman sistem (is_system) tidak bisa dihapus dan slug-nya tetap.
CREATE TABLE pages (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    slug TEXT NOT NULL UNIQUE CHECK (slug ~ '^[a-z0-9]+(-[a-z0-9]+)*$'),
    title TEXT NOT NULL CHECK (char_length(title) BETWEEN 2 AND 120),
    body_markdown TEXT NOT NULL DEFAULT '',
    body_html TEXT NOT NULL DEFAULT '',
    meta_description TEXT,
    is_system BOOLEAN NOT NULL DEFAULT FALSE,
    is_published BOOLEAN NOT NULL DEFAULT TRUE,
    show_in_footer BOOLEAN NOT NULL DEFAULT TRUE,
    sort_order INTEGER NOT NULL DEFAULT 0,
    updated_by BIGINT REFERENCES users (id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TRIGGER pages_set_updated_at BEFORE UPDATE ON pages
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE TABLE faqs (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    question TEXT NOT NULL CHECK (char_length(question) BETWEEN 5 AND 200),
    answer_markdown TEXT NOT NULL,
    answer_html TEXT NOT NULL,
    sort_order INTEGER NOT NULL DEFAULT 0,
    is_published BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX faqs_published_idx ON faqs (sort_order, id) WHERE is_published;

CREATE TRIGGER faqs_set_updated_at BEFORE UPDATE ON faqs
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE TABLE testimonials (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    author_name TEXT NOT NULL CHECK (char_length(author_name) BETWEEN 2 AND 80),
    author_role TEXT,
    city TEXT,
    rating SMALLINT NOT NULL CHECK (rating BETWEEN 1 AND 5),
    quote TEXT NOT NULL CHECK (char_length(quote) BETWEEN 10 AND 600),
    photo_path TEXT,
    is_featured BOOLEAN NOT NULL DEFAULT FALSE,
    is_published BOOLEAN NOT NULL DEFAULT TRUE,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX testimonials_published_idx ON testimonials (sort_order, id) WHERE is_published;

CREATE TRIGGER testimonials_set_updated_at BEFORE UPDATE ON testimonials
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();
