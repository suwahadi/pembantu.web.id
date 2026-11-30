-- Switch on/off per jenis email notifikasi (D48). Jenis tanpa baris dianggap aktif.
CREATE TABLE email_preferences (
    kind TEXT PRIMARY KEY,
    enabled BOOLEAN NOT NULL,
    updated_by BIGINT REFERENCES users (id) ON DELETE SET NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
