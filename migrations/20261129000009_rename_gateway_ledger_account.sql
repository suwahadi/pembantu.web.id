-- Akun ledger sumber dana masuk tidak lagi memakai nama penyedia payment gateway,
-- agar penyedia bisa diganti tanpa mengubah nama akun yang tampil di panel admin.
UPDATE wallet_ledgers SET debit_account = 'external:gateway' WHERE debit_account = 'external:midtrans';
UPDATE wallet_ledgers SET credit_account = 'external:gateway' WHERE credit_account = 'external:midtrans';
