-- Daftar notifikasi per pengguna (lonceng dan halaman notifikasi), termasuk yang sudah dibaca.
CREATE INDEX notifications_user_created_idx ON notifications (user_id, created_at DESC);

-- Pemeriksaan dedupe notifikasi "verifikasi baru menunggu" per data (D46).
CREATE INDEX notifications_pending_key_idx ON notifications ((data ->> 'key'), created_at)
    WHERE kind = 'verification_pending';

-- Urutan default daftar audit log dan wallet ledger di panel admin tanpa filter.
CREATE INDEX audit_logs_created_idx ON audit_logs (created_at DESC, id DESC);
CREATE INDEX wallet_ledgers_created_idx ON wallet_ledgers (created_at DESC, id DESC);

-- Pembersihan berkala job yang sudah selesai.
CREATE INDEX jobs_done_idx ON jobs (queue, done_at) WHERE done_at IS NOT NULL;
