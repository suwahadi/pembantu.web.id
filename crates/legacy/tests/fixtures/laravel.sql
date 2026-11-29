
SET statement_timeout = 0;
SET lock_timeout = 0;
SET idle_in_transaction_session_timeout = 0;
SET client_encoding = 'UTF8';
SET standard_conforming_strings = on;
SELECT pg_catalog.set_config('search_path', '', false);
SET check_function_bodies = false;
SET xmloption = content;
SET client_min_messages = warning;
SET row_security = off;

SET default_tablespace = '';

SET default_table_access_method = heap;

CREATE TABLE public.agencies (
    id bigint NOT NULL,
    user_id bigint NOT NULL,
    company_name character varying(100) NOT NULL,
    description text,
    business_license_no character varying(50),
    tax_id character varying(50),
    phone character varying(20),
    address text,
    primary_bank_account_id bigint,
    verification_status character varying(255) DEFAULT 'unverified'::character varying NOT NULL,
    verified_at timestamp(0) without time zone,
    rejection_reason text,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone,
    deleted_at timestamp(0) without time zone,
    location_id bigint,
    rating_avg numeric(3,2),
    orders_completed_count integer DEFAULT 0 NOT NULL,
    CONSTRAINT agencies_verification_status_check CHECK (((verification_status)::text = ANY ((ARRAY['unverified'::character varying, 'verified'::character varying, 'rejected'::character varying])::text[])))
);

CREATE SEQUENCE public.agencies_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.agencies_id_seq OWNED BY public.agencies.id;

CREATE TABLE public.audit_logs (
    id bigint NOT NULL,
    action character varying(100) NOT NULL,
    model_type character varying(100) NOT NULL,
    model_id bigint NOT NULL,
    actor_user_id bigint,
    actor_type character varying(50),
    before_data json,
    after_data json,
    ip_address character varying(45),
    user_agent text,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone
);

CREATE SEQUENCE public.audit_logs_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.audit_logs_id_seq OWNED BY public.audit_logs.id;

CREATE TABLE public.bank_accounts (
    id bigint NOT NULL,
    owner_type character varying(191) NOT NULL,
    owner_id bigint NOT NULL,
    bank_code character varying(10) NOT NULL,
    bank_name character varying(100) NOT NULL,
    account_no character varying(30) NOT NULL,
    account_name character varying(120) NOT NULL,
    verified_status character varying(255) DEFAULT 'unverified'::character varying NOT NULL,
    verified_at timestamp(0) without time zone,
    admin_note text,
    is_primary boolean DEFAULT false NOT NULL,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone,
    deleted_at timestamp(0) without time zone,
    CONSTRAINT bank_accounts_verified_status_check CHECK (((verified_status)::text = ANY ((ARRAY['unverified'::character varying, 'verified'::character varying, 'rejected'::character varying])::text[])))
);

CREATE SEQUENCE public.bank_accounts_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.bank_accounts_id_seq OWNED BY public.bank_accounts.id;

CREATE TABLE public.contracts (
    id bigint NOT NULL,
    contract_no character varying(50) NOT NULL,
    order_id bigint,
    start_date date NOT NULL,
    end_date date,
    job_scope text NOT NULL,
    location_address text NOT NULL,
    terms_conditions text,
    visitor_signed boolean DEFAULT false NOT NULL,
    visitor_signed_at timestamp(0) without time zone,
    agency_signed boolean DEFAULT false NOT NULL,
    agency_signed_at timestamp(0) without time zone,
    metadata json,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone,
    work_days character varying(40),
    work_hours character varying(40),
    location_id bigint,
    scope_of_work text,
    overtime_rules text,
    total_price_idr bigint DEFAULT '0'::bigint NOT NULL,
    platform_fee_idr bigint DEFAULT '0'::bigint NOT NULL,
    other_fee_idr bigint DEFAULT '0'::bigint NOT NULL,
    status character varying(32) DEFAULT 'draft'::character varying NOT NULL
);

CREATE SEQUENCE public.contracts_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.contracts_id_seq OWNED BY public.contracts.id;

CREATE TABLE public.dispute_evidences (
    id bigint NOT NULL,
    dispute_id bigint NOT NULL,
    submitted_by_type character varying(50) NOT NULL,
    submitted_by_id bigint NOT NULL,
    file_path character varying(191) NOT NULL,
    description character varying(255),
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone
);

CREATE SEQUENCE public.dispute_evidences_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.dispute_evidences_id_seq OWNED BY public.dispute_evidences.id;

CREATE TABLE public.disputes (
    id bigint NOT NULL,
    order_id bigint NOT NULL,
    opened_by_user_id bigint NOT NULL,
    status character varying(50) NOT NULL,
    complaint text NOT NULL,
    decision character varying(50),
    refund_amount_idr bigint DEFAULT '0'::bigint NOT NULL,
    release_amount_idr bigint DEFAULT '0'::bigint NOT NULL,
    resolution_note text,
    resolved_by_user_id bigint,
    resolved_at timestamp(0) without time zone,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone,
    deleted_at timestamp(0) without time zone
);

CREATE SEQUENCE public.disputes_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.disputes_id_seq OWNED BY public.disputes.id;

CREATE TABLE public.escrow_holds (
    id bigint NOT NULL,
    order_id bigint NOT NULL,
    amount_idr bigint NOT NULL,
    status character varying(50) NOT NULL,
    held_at timestamp(0) without time zone,
    released_at timestamp(0) without time zone,
    refunded_at timestamp(0) without time zone,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone
);

CREATE SEQUENCE public.escrow_holds_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.escrow_holds_id_seq OWNED BY public.escrow_holds.id;

CREATE TABLE public.locations (
    id bigint NOT NULL,
    city character varying(100) NOT NULL,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone,
    slug character varying(80)
);

CREATE SEQUENCE public.locations_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.locations_id_seq OWNED BY public.locations.id;

CREATE SEQUENCE public.migrations_id_seq
    AS integer
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

CREATE TABLE public.notifications (
    id uuid NOT NULL,
    notifiable_type character varying(191) NOT NULL,
    notifiable_id bigint NOT NULL,
    type character varying(191) NOT NULL,
    data text NOT NULL,
    read_at timestamp(0) without time zone,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone
);

CREATE TABLE public.order_events (
    id bigint NOT NULL,
    order_id bigint NOT NULL,
    event_type character varying(100) NOT NULL,
    status_from character varying(50),
    status_to character varying(50),
    actor_user_id bigint,
    actor_type character varying(50),
    description text,
    metadata json,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone
);

CREATE SEQUENCE public.order_events_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.order_events_id_seq OWNED BY public.order_events.id;

CREATE TABLE public.orders (
    id bigint NOT NULL,
    code character varying(50) NOT NULL,
    visitor_user_id bigint NOT NULL,
    agency_id bigint NOT NULL,
    worker_id bigint NOT NULL,
    category_id bigint NOT NULL,
    contract_id bigint,
    status character varying(50) NOT NULL,
    start_date date NOT NULL,
    end_date date,
    subtotal_idr bigint NOT NULL,
    platform_fee_idr bigint DEFAULT '0'::bigint NOT NULL,
    total_idr bigint NOT NULL,
    notes text,
    completed_at timestamp(0) without time zone,
    cancelled_at timestamp(0) without time zone,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone,
    deleted_at timestamp(0) without time zone,
    currency character(3) DEFAULT 'IDR'::bpchar NOT NULL
);

CREATE SEQUENCE public.orders_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.orders_id_seq OWNED BY public.orders.id;

CREATE TABLE public.payment_attempts (
    id bigint NOT NULL,
    order_id bigint NOT NULL,
    midtrans_order_id character varying(100) NOT NULL,
    transaction_id character varying(100),
    amount_idr bigint NOT NULL,
    status character varying(50) NOT NULL,
    raw_payload json,
    callback_received_at timestamp(0) without time zone,
    processed_at timestamp(0) without time zone,
    error_message text,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone
);

CREATE SEQUENCE public.payment_attempts_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.payment_attempts_id_seq OWNED BY public.payment_attempts.id;

CREATE TABLE public.payments (
    id bigint NOT NULL,
    order_id bigint NOT NULL,
    midtrans_order_id character varying(100) NOT NULL,
    transaction_id character varying(100),
    status character varying(50) NOT NULL,
    amount_idr bigint NOT NULL,
    payment_method character varying(50),
    request_payload json,
    last_callback_payload json,
    settled_at timestamp(0) without time zone,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone
);

CREATE SEQUENCE public.payments_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.payments_id_seq OWNED BY public.payments.id;

CREATE TABLE public.payouts (
    id bigint NOT NULL,
    order_id bigint NOT NULL,
    agency_id bigint NOT NULL,
    bank_account_id bigint NOT NULL,
    amount_idr bigint NOT NULL,
    status character varying(50) NOT NULL,
    proof_file_path character varying(255),
    paid_at timestamp(0) without time zone,
    notes text,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone,
    bank_name_snapshot character varying(100),
    account_no_snapshot character varying(50),
    account_name_snapshot character varying(150),
    transfer_ref character varying(150),
    verified_by_admin_user_id bigint,
    verified_at timestamp(0) without time zone,
    admin_note text
);

CREATE SEQUENCE public.payouts_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.payouts_id_seq OWNED BY public.payouts.id;

CREATE TABLE public.refunds (
    id bigint NOT NULL,
    order_id bigint,
    payee_type character varying(50) NOT NULL,
    payee_id bigint NOT NULL,
    bank_account_id bigint NOT NULL,
    amount_idr bigint NOT NULL,
    status character varying(50) NOT NULL,
    reason character varying(255),
    proof_file_path character varying(255),
    paid_at timestamp(0) without time zone,
    notes text,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone,
    bank_name_snapshot character varying(100),
    account_no_snapshot character varying(50),
    account_name_snapshot character varying(150),
    transfer_ref character varying(150),
    verified_by_admin_user_id bigint,
    verified_at timestamp(0) without time zone,
    admin_note text
);

CREATE SEQUENCE public.refunds_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.refunds_id_seq OWNED BY public.refunds.id;

CREATE TABLE public.reviews (
    id bigint NOT NULL,
    order_id bigint NOT NULL,
    reviewer_user_id bigint NOT NULL,
    reviewed_worker_id bigint NOT NULL,
    rating integer NOT NULL,
    comment text,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone
);

CREATE SEQUENCE public.reviews_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.reviews_id_seq OWNED BY public.reviews.id;

CREATE TABLE public.roles (
    id bigint NOT NULL,
    name character varying(191) NOT NULL,
    label character varying(191),
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone
);

CREATE SEQUENCE public.roles_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.roles_id_seq OWNED BY public.roles.id;

CREATE TABLE public.service_categories (
    id bigint NOT NULL,
    name character varying(100) NOT NULL,
    slug character varying(100) NOT NULL,
    description text,
    icon character varying(100),
    sort_order integer DEFAULT 0 NOT NULL,
    is_active boolean DEFAULT true NOT NULL,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone,
    code character varying(32)
);

CREATE SEQUENCE public.service_categories_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.service_categories_id_seq OWNED BY public.service_categories.id;

CREATE TABLE public.service_skills (
    id bigint NOT NULL,
    category_id bigint NOT NULL,
    name character varying(100) NOT NULL,
    description text,
    sort_order integer DEFAULT 0 NOT NULL,
    is_active boolean DEFAULT true NOT NULL,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone
);

CREATE SEQUENCE public.service_skills_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.service_skills_id_seq OWNED BY public.service_skills.id;

CREATE TABLE public.user_roles (
    id bigint NOT NULL,
    user_id bigint NOT NULL,
    role_id bigint NOT NULL,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone
);

CREATE SEQUENCE public.user_roles_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.user_roles_id_seq OWNED BY public.user_roles.id;

CREATE TABLE public.users (
    id bigint NOT NULL,
    name character varying(191) NOT NULL,
    email character varying(191) NOT NULL,
    email_verified_at timestamp(0) without time zone,
    password character varying(191) NOT NULL,
    phone character varying(20),
    address text,
    primary_bank_account_id bigint,
    last_login_at timestamp(0) without time zone,
    remember_token character varying(100),
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone,
    deleted_at timestamp(0) without time zone,
    status character varying(32) DEFAULT 'active'::character varying NOT NULL
);

CREATE SEQUENCE public.users_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.users_id_seq OWNED BY public.users.id;

CREATE TABLE public.wallet_ledgers (
    id bigint NOT NULL,
    entry_key character varying(255) NOT NULL,
    debit_account character varying(50) NOT NULL,
    credit_account character varying(50) NOT NULL,
    amount_idr bigint NOT NULL,
    ref_type character varying(50) NOT NULL,
    ref_id bigint NOT NULL,
    description text,
    metadata json,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone
);

CREATE SEQUENCE public.wallet_ledgers_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.wallet_ledgers_id_seq OWNED BY public.wallet_ledgers.id;

CREATE TABLE public.worker_documents (
    id bigint NOT NULL,
    worker_id bigint NOT NULL,
    document_type character varying(50) NOT NULL,
    document_no character varying(50) NOT NULL,
    file_path character varying(191) NOT NULL,
    issued_at date,
    expired_at date,
    verification_status character varying(255) DEFAULT 'unverified'::character varying NOT NULL,
    verified_at timestamp(0) without time zone,
    rejection_reason text,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone,
    CONSTRAINT worker_documents_verification_status_check CHECK (((verification_status)::text = ANY ((ARRAY['unverified'::character varying, 'verified'::character varying, 'rejected'::character varying])::text[])))
);

CREATE SEQUENCE public.worker_documents_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.worker_documents_id_seq OWNED BY public.worker_documents.id;

CREATE TABLE public.worker_service_areas (
    id bigint NOT NULL,
    worker_id bigint NOT NULL,
    location_id bigint NOT NULL,
    radius_km integer DEFAULT 5 NOT NULL,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone,
    is_primary boolean DEFAULT false NOT NULL,
    additional_fee_idr bigint DEFAULT '0'::bigint NOT NULL,
    notes text,
    is_active boolean DEFAULT true NOT NULL
);

CREATE SEQUENCE public.worker_service_areas_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.worker_service_areas_id_seq OWNED BY public.worker_service_areas.id;

CREATE TABLE public.worker_service_pricings (
    id bigint NOT NULL,
    worker_id bigint NOT NULL,
    pricing_type character varying(255) DEFAULT 'daily'::character varying NOT NULL,
    price_idr bigint NOT NULL,
    min_duration integer,
    max_duration integer,
    description text,
    is_active boolean DEFAULT true NOT NULL,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone,
    is_default boolean DEFAULT false NOT NULL,
    sort_order integer DEFAULT 0 NOT NULL,
    min_order_amount bigint DEFAULT '0'::bigint NOT NULL,
    effective_date date,
    expiry_date date,
    CONSTRAINT worker_service_pricings_pricing_type_check CHECK (((pricing_type)::text = ANY ((ARRAY['hourly'::character varying, 'daily'::character varying, 'weekly'::character varying, 'monthly'::character varying, 'project'::character varying])::text[])))
);

CREATE SEQUENCE public.worker_service_pricings_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.worker_service_pricings_id_seq OWNED BY public.worker_service_pricings.id;

CREATE TABLE public.worker_skills (
    id bigint NOT NULL,
    worker_id bigint NOT NULL,
    skill_id bigint NOT NULL,
    proficiency_level character varying(255) DEFAULT 'basic'::character varying NOT NULL,
    experience_years integer DEFAULT 0 NOT NULL,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone,
    is_primary boolean DEFAULT false NOT NULL,
    sort_order integer DEFAULT 0 NOT NULL,
    notes text,
    CONSTRAINT worker_skills_proficiency_level_check CHECK (((proficiency_level)::text = ANY ((ARRAY['basic'::character varying, 'intermediate'::character varying, 'advanced'::character varying, 'expert'::character varying])::text[])))
);

CREATE SEQUENCE public.worker_skills_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.worker_skills_id_seq OWNED BY public.worker_skills.id;

CREATE TABLE public.workers (
    id bigint NOT NULL,
    agency_id bigint NOT NULL,
    category_id bigint NOT NULL,
    name character varying(100) NOT NULL,
    bio text,
    phone character varying(20),
    verification_status character varying(255) DEFAULT 'unverified'::character varying NOT NULL,
    verified_at timestamp(0) without time zone,
    rejection_reason text,
    experience_years integer DEFAULT 0 NOT NULL,
    rating numeric(3,2) DEFAULT '0'::numeric NOT NULL,
    total_reviews integer DEFAULT 0 NOT NULL,
    total_completed_orders integer DEFAULT 0 NOT NULL,
    is_available boolean DEFAULT true NOT NULL,
    created_at timestamp(0) without time zone,
    updated_at timestamp(0) without time zone,
    deleted_at timestamp(0) without time zone,
    gender character varying(10),
    birth_date date,
    photo_path character varying(255),
    availability_status character varying(32) DEFAULT 'available'::character varying NOT NULL,
    public_id character varying(16),
    is_active boolean DEFAULT true NOT NULL,
    location_id bigint,
    CONSTRAINT workers_verification_status_check CHECK (((verification_status)::text = ANY ((ARRAY['unverified'::character varying, 'verified'::character varying, 'rejected'::character varying])::text[])))
);

CREATE SEQUENCE public.workers_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;

ALTER SEQUENCE public.workers_id_seq OWNED BY public.workers.id;

ALTER TABLE ONLY public.agencies ALTER COLUMN id SET DEFAULT nextval('public.agencies_id_seq'::regclass);

ALTER TABLE ONLY public.audit_logs ALTER COLUMN id SET DEFAULT nextval('public.audit_logs_id_seq'::regclass);

ALTER TABLE ONLY public.bank_accounts ALTER COLUMN id SET DEFAULT nextval('public.bank_accounts_id_seq'::regclass);

ALTER TABLE ONLY public.contracts ALTER COLUMN id SET DEFAULT nextval('public.contracts_id_seq'::regclass);

ALTER TABLE ONLY public.dispute_evidences ALTER COLUMN id SET DEFAULT nextval('public.dispute_evidences_id_seq'::regclass);

ALTER TABLE ONLY public.disputes ALTER COLUMN id SET DEFAULT nextval('public.disputes_id_seq'::regclass);

ALTER TABLE ONLY public.escrow_holds ALTER COLUMN id SET DEFAULT nextval('public.escrow_holds_id_seq'::regclass);

ALTER TABLE ONLY public.locations ALTER COLUMN id SET DEFAULT nextval('public.locations_id_seq'::regclass);

ALTER TABLE ONLY public.order_events ALTER COLUMN id SET DEFAULT nextval('public.order_events_id_seq'::regclass);

ALTER TABLE ONLY public.orders ALTER COLUMN id SET DEFAULT nextval('public.orders_id_seq'::regclass);

ALTER TABLE ONLY public.payment_attempts ALTER COLUMN id SET DEFAULT nextval('public.payment_attempts_id_seq'::regclass);

ALTER TABLE ONLY public.payments ALTER COLUMN id SET DEFAULT nextval('public.payments_id_seq'::regclass);

ALTER TABLE ONLY public.payouts ALTER COLUMN id SET DEFAULT nextval('public.payouts_id_seq'::regclass);

ALTER TABLE ONLY public.refunds ALTER COLUMN id SET DEFAULT nextval('public.refunds_id_seq'::regclass);

ALTER TABLE ONLY public.reviews ALTER COLUMN id SET DEFAULT nextval('public.reviews_id_seq'::regclass);

ALTER TABLE ONLY public.roles ALTER COLUMN id SET DEFAULT nextval('public.roles_id_seq'::regclass);

ALTER TABLE ONLY public.service_categories ALTER COLUMN id SET DEFAULT nextval('public.service_categories_id_seq'::regclass);

ALTER TABLE ONLY public.service_skills ALTER COLUMN id SET DEFAULT nextval('public.service_skills_id_seq'::regclass);

ALTER TABLE ONLY public.user_roles ALTER COLUMN id SET DEFAULT nextval('public.user_roles_id_seq'::regclass);

ALTER TABLE ONLY public.users ALTER COLUMN id SET DEFAULT nextval('public.users_id_seq'::regclass);

ALTER TABLE ONLY public.wallet_ledgers ALTER COLUMN id SET DEFAULT nextval('public.wallet_ledgers_id_seq'::regclass);

ALTER TABLE ONLY public.worker_documents ALTER COLUMN id SET DEFAULT nextval('public.worker_documents_id_seq'::regclass);

ALTER TABLE ONLY public.worker_service_areas ALTER COLUMN id SET DEFAULT nextval('public.worker_service_areas_id_seq'::regclass);

ALTER TABLE ONLY public.worker_service_pricings ALTER COLUMN id SET DEFAULT nextval('public.worker_service_pricings_id_seq'::regclass);

ALTER TABLE ONLY public.worker_skills ALTER COLUMN id SET DEFAULT nextval('public.worker_skills_id_seq'::regclass);

ALTER TABLE ONLY public.workers ALTER COLUMN id SET DEFAULT nextval('public.workers_id_seq'::regclass);

INSERT INTO public.agencies VALUES (1, 5, 'PT Jasa Profesional', 'Agensi penyedia jasa profesional', NULL, NULL, '081512345678', NULL, NULL, 'verified', '2026-11-29 13:07:09', NULL, '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, NULL, NULL, 0);
INSERT INTO public.agencies VALUES (2, 6, 'CV Tenaga Kerja Indonesia', 'Agensi penyedia jasa profesional', NULL, NULL, '082623456789', NULL, NULL, 'verified', '2026-11-29 13:07:09', NULL, '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, NULL, NULL, 0);
INSERT INTO public.agencies VALUES (3, 13, 'PT Sudah Tutup', NULL, NULL, NULL, NULL, NULL, NULL, 'verified', NULL, NULL, '2026-01-12 09:00:00', '2026-01-12 09:00:00', '2026-02-01 09:00:00', NULL, NULL, 0);

INSERT INTO public.bank_accounts VALUES (1, 'App\Models\User', 2, 'BCA', 'Bank Central Asia', '1234567890', 'Anwar Abdullah', 'verified', '2026-11-29 13:07:09', NULL, true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL);
INSERT INTO public.bank_accounts VALUES (2, 'App\Models\User', 3, 'MANDIRI', 'Bank Mandiri', '0987654321', 'Siti Nurhaliza', 'verified', '2026-11-29 13:07:09', NULL, true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL);
INSERT INTO public.bank_accounts VALUES (3, 'App\Models\Agency', 1, 'BCA', 'Bank Central Asia', '1111111111', 'PT Jasa Profesional', 'verified', '2026-11-29 13:07:09', NULL, true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL);
INSERT INTO public.bank_accounts VALUES (4, 'App\Models\Agency', 2, 'BNI', 'Bank Negara Indonesia', '2222222222', 'CV Tenaga Kerja Indonesia', 'verified', '2026-11-29 13:07:09', NULL, true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL);
INSERT INTO public.bank_accounts VALUES (5, 'App\Models\User', 3, 'BRI', 'Bank Rakyat Indonesia', '12-34', 'Siti Nurhaliza', 'unverified', NULL, NULL, false, '2026-11-29 13:17:25', '2026-11-29 13:17:25', NULL);
INSERT INTO public.bank_accounts VALUES (6, 'App\Models\Agency', 3, 'BCA', 'Bank Central Asia', '5555555555', 'PT Sudah Tutup', 'verified', NULL, NULL, true, '2026-11-29 13:17:25', '2026-11-29 13:17:25', NULL);

INSERT INTO public.contracts VALUES (1, 'CTR-2401-001', 1, '2026-09-01', '2026-10-31', 'ART full-time, 6 hari/minggu, 8 jam/hari', 'Jakarta Pusat', 'Benefit: mess + makan. Diperbolehkan membawa anak kecil jika ada.', true, '2026-09-30 13:07:09', true, '2026-09-30 13:07:09', '"{\"special_note\":\"Diperbolehkan membawa anak kecil jika ada\"}"', '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, NULL, NULL, NULL, NULL, 0, 0, 0, 'draft');
INSERT INTO public.contracts VALUES (2, 'CTR-2402-005', 2, '2026-10-15', '2027-03-15', 'Baby sitter, 5 hari/minggu, 7 jam/hari. Butuh skill merawat bayi.', 'Jakarta Pusat', 'Benefit: mess + makan. Khusus bayi 6 bulan.', true, '2026-10-30 13:07:09', true, '2026-10-30 13:07:09', '"{\"special_note\":\"butuh skill merawat bayi\"}"', '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, NULL, NULL, NULL, NULL, 0, 0, 0, 'draft');

INSERT INTO public.dispute_evidences VALUES (1, 1, 'App\Models\User', 2, 'evidence/dispute_1_chat.png', 'Screenshot chat dengan agency', '2026-11-08 13:07:09', '2026-11-29 13:07:09');
INSERT INTO public.dispute_evidences VALUES (2, 2, 'App\Models\User', 2, 'dummy/evidence_1.pdf', 'Dummy evidence document for dispute #1', '2026-11-29 13:07:09', '2026-11-29 13:07:09');

INSERT INTO public.disputes VALUES (1, 2, 2, 'resolved', 'Kualitas pekerjaan buruk. Pekerjaan tidak sesuai dengan yang diharapkan.', 'partial_refund', 3000000, 6000000, 'Refund parsial diberikan, sisanya dibayarkan ke agency.', 1, '2026-11-15 13:07:09', '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL);
INSERT INTO public.disputes VALUES (2, 1, 2, 'open', 'Dummy complaint for testing admin panel #1', NULL, 0, 0, NULL, NULL, NULL, '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL);

INSERT INTO public.locations VALUES (1, 'Jakarta Pusat', '2026-02-19 15:17:00', '2026-02-19 15:17:00', 'jakarta-pusat');
INSERT INTO public.locations VALUES (2, 'Jakarta Selatan', '2026-02-19 15:17:00', '2026-02-19 15:17:00', 'jakarta-selatan');
INSERT INTO public.locations VALUES (3, 'Jakarta Barat', '2026-02-19 15:17:00', '2026-02-19 15:17:00', 'jakarta-barat');
INSERT INTO public.locations VALUES (4, 'Jakarta Timur', '2026-02-19 15:17:01', '2026-02-19 15:17:01', 'jakarta-timur');
INSERT INTO public.locations VALUES (5, 'Jakarta Utara', '2026-02-19 15:17:01', '2026-02-19 15:17:01', 'jakarta-utara');
INSERT INTO public.locations VALUES (6, 'Bogor', '2026-02-19 15:17:01', '2026-02-19 15:17:01', 'bogor');
INSERT INTO public.locations VALUES (7, 'Depok', '2026-02-19 15:17:01', '2026-02-19 15:17:01', 'depok');
INSERT INTO public.locations VALUES (8, 'Tangerang', '2026-02-19 15:17:01', '2026-02-19 15:17:01', 'tangerang');
INSERT INTO public.locations VALUES (9, 'Bekasi', '2026-02-19 15:17:01', '2026-02-19 15:17:01', 'bekasi');
INSERT INTO public.locations VALUES (10, 'Tangerang Selatan', '2026-02-19 15:17:01', '2026-02-19 15:17:01', 'tangerang-selatan');

INSERT INTO public.orders VALUES (1, 'ORD-2401-001', 2, 1, 1, 1, NULL, 'completed', '2026-09-01', '2026-10-31', 7500000, 0, 7500000, 'Pekerjaan rutin ART full-time', '2026-10-29 13:07:09', NULL, '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, 'IDR');
INSERT INTO public.orders VALUES (2, 'ORD-2402-005', 2, 1, 1, 2, NULL, 'disputed', '2026-10-15', '2027-03-15', 9000000, 0, 9000000, 'Baby sitter untuk bayi 6 bulan', NULL, NULL, '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, 'IDR');
INSERT INTO public.orders VALUES (3, 'ORD-2403-010', 3, 2, 2, 1, NULL, 'canceled', '2026-10-18', '2026-11-15', 6000000, 0, 6000000, 'Order dibatalkan karena gagal pembayaran', NULL, NULL, '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, 'IDR');

INSERT INTO public.payment_attempts VALUES (1, 1, 'MID-ORD-1', 'TXN-gYJ7PBsb7Fon', 7500000, 'pending', '"{\"status\":\"pending\",\"redirect_url\":\"https:\\\/\\\/app.midtrans.com\\\/snap\\\/v2\\\/vtweb\\\/...\"}"', '2026-09-29 13:07:09', '2026-09-29 13:07:09', NULL, '2026-11-29 13:07:09', '2026-11-29 13:07:09');
INSERT INTO public.payment_attempts VALUES (2, 1, 'MID-ORD-1-settlement', 'TXN-ACJMlFh6KCRL-SETTLE', 7500000, 'settlement', '"{\"transaction_status\":\"settlement\",\"transaction_id\":\"TXN-9PhIuMmkuIhV\",\"gross_amount\":\"7500000.00\",\"payment_type\":\"credit_card\",\"status_message\":\"Success, transaction found\"}"', '2026-09-30 13:07:09', '2026-09-30 13:07:09', NULL, '2026-11-29 13:07:09', '2026-11-29 13:07:09');
INSERT INTO public.payment_attempts VALUES (3, 2, 'MID-ORD-2', 'TXN-aHZDlUNLMrQE', 9000000, 'pending', '"{\"status\":\"pending\"}"', '2026-11-01 13:07:09', '2026-11-01 13:07:09', NULL, '2026-11-29 13:07:09', '2026-11-29 13:07:09');
INSERT INTO public.payment_attempts VALUES (4, 2, 'MID-ORD-2-settlement', 'TXN-WTpaGYzab0xb-SETTLE', 9000000, 'settlement', '"{\"transaction_status\":\"settlement\",\"transaction_id\":\"TXN-3kHvSFIcSnWT\",\"gross_amount\":\"9000000.00\",\"payment_type\":\"credit_card\",\"status_message\":\"Success, transaction found\"}"', '2026-11-08 13:07:09', '2026-11-08 13:07:09', NULL, '2026-11-29 13:07:09', '2026-11-29 13:07:09');
INSERT INTO public.payment_attempts VALUES (5, 3, 'MID-ORD-3', 'TXN-3TWBj6dumKMn', 6000000, 'pending', '"{\"status\":\"pending\",\"redirect_url\":\"https:\\\/\\\/app.midtrans.com\\\/snap\\\/v2\\\/vtweb\\\/...\"}"', '2026-10-18 13:07:09', '2026-10-18 13:07:09', NULL, '2026-11-29 13:07:09', '2026-11-29 13:07:09');
INSERT INTO public.payment_attempts VALUES (6, 3, 'MID-ORD-3-deny', 'TXN-n3Kx1i2TyuaP-DENY', 6000000, 'deny', '"{\"transaction_status\":\"deny\",\"transaction_id\":\"TXN-agSaqB8NlyaD\",\"gross_amount\":\"6000000.00\",\"payment_type\":\"credit_card\",\"status_message\":\"Transaction denied\",\"fraud_status\":\"accept\"}"', '2026-10-18 13:37:09', '2026-10-18 13:37:09', NULL, '2026-11-29 13:07:09', '2026-11-29 13:07:09');

INSERT INTO public.payments VALUES (1, 1, 'MID-ORD-1', 'TXN-gYJ7PBsb7Fon', 'settlement', 7500000, 'credit_card', '"{\"transaction_details\":{\"order_id\":\"ORD-2401-001\",\"gross_amount\":7500000},\"customer_details\":{\"email\":\"anwar@example.com\",\"first_name\":\"Anwar Abdullah\"}}"', '"{\"transaction_status\":\"settlement\",\"transaction_id\":\"TXN-9PhIuMmkuIhV\",\"gross_amount\":\"7500000.00\",\"payment_type\":\"credit_card\",\"status_message\":\"Success, transaction found\"}"', '2026-09-30 13:07:09', '2026-11-29 13:07:09', '2026-11-29 13:07:09');
INSERT INTO public.payments VALUES (2, 2, 'MID-ORD-2', 'TXN-aHZDlUNLMrQE', 'settlement', 9000000, 'credit_card', '"{\"transaction_details\":{\"order_id\":\"ORD-2402-005\",\"gross_amount\":9000000},\"customer_details\":{\"email\":\"anwar@example.com\",\"first_name\":\"Anwar Abdullah\"}}"', '"{\"transaction_status\":\"settlement\",\"transaction_id\":\"TXN-3kHvSFIcSnWT\",\"gross_amount\":\"9000000.00\",\"payment_type\":\"credit_card\",\"status_message\":\"Success, transaction found\"}"', '2026-11-08 13:07:09', '2026-11-29 13:07:09', '2026-11-29 13:07:09');
INSERT INTO public.payments VALUES (3, 3, 'MID-ORD-3', 'TXN-3TWBj6dumKMn', 'deny', 6000000, 'credit_card', '"{\"transaction_details\":{\"order_id\":\"ORD-2403-010\",\"gross_amount\":6000000},\"customer_details\":{\"email\":\"siti@example.com\",\"first_name\":\"Siti Nurhaliza\"}}"', '"{\"transaction_status\":\"deny\",\"transaction_id\":\"TXN-agSaqB8NlyaD\",\"gross_amount\":\"6000000.00\",\"payment_type\":\"credit_card\",\"status_message\":\"Transaction denied\",\"fraud_status\":\"accept\"}"', NULL, '2026-11-29 13:07:09', '2026-11-29 13:07:09');

INSERT INTO public.payouts VALUES (1, 1, 1, 3, 6500000, 'paid', NULL, '2026-10-31 13:07:09', 'Full payout for completed order', '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, NULL, NULL, NULL, NULL, NULL, NULL);
INSERT INTO public.payouts VALUES (2, 2, 1, 3, 6000000, 'paid', NULL, '2026-11-18 13:07:09', 'Payout setelah dispute (partial)', '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, NULL, NULL, NULL, NULL, NULL, NULL);

INSERT INTO public.refunds VALUES (1, 2, 'App\Models\User', 2, 1, 3000000, 'paid', 'Dispute resolved - partial refund', NULL, '2026-11-17 13:07:09', 'Partial refund due to dispute resolution', '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, NULL, NULL, NULL, NULL, NULL, NULL);
INSERT INTO public.refunds VALUES (2, 3, 'App\Models\User', 3, 2, 6000000, 'paid', 'Payment denied - auto refund', NULL, '2026-10-18 14:07:09', 'System auto-refund due to payment denial', '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, NULL, NULL, NULL, NULL, NULL, NULL);
INSERT INTO public.refunds VALUES (3, 1, 'App\Models\User', 2, 1, 2500000, 'queued', 'Dummy refund for testing admin panel #1', NULL, NULL, 'Dummy queued refund for testing admin panel #1', '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, NULL, NULL, NULL, NULL, NULL, NULL);
INSERT INTO public.refunds VALUES (4, 2, 'App\Models\User', 2, 1, 2750000, 'queued', 'Dummy refund for testing admin panel #2', NULL, NULL, 'Dummy queued refund for testing admin panel #2', '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, NULL, NULL, NULL, NULL, NULL, NULL);

INSERT INTO public.roles VALUES (1, 'admin', 'Administrator', '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.roles VALUES (2, 'agency', 'Agency Partner', '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.roles VALUES (3, 'visitor', 'Visitor/Customer', '2026-11-29 13:07:07', '2026-11-29 13:07:07');

INSERT INTO public.service_categories VALUES (1, 'ART / PRT', 'art-prt', 'Asisten Rumah Tangga / Pembantu Rumah Tangga', 'mop', 1, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07', NULL);
INSERT INTO public.service_categories VALUES (2, 'Babysitter', 'babysitter', 'Perawatan Anak dan Bayi', 'baby', 2, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07', NULL);
INSERT INTO public.service_categories VALUES (3, 'Perawat Lansia', 'perawat-lansia', 'Perawatan dan Pendampingan Lansia', 'heartpulse', 3, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07', NULL);
INSERT INTO public.service_categories VALUES (4, 'Tukang Kebun', 'tukang-kebun', 'Layanan Berkebun dan Perawatan Taman', 'leaf', 4, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07', NULL);
INSERT INTO public.service_categories VALUES (5, 'Sopir', 'sopir', 'Jasa Pengiriman dan Pengemudi', 'car', 5, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07', NULL);

INSERT INTO public.service_skills VALUES (1, 1, 'Membersihkan Rumah', NULL, 1, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (2, 1, 'Mencuci Pakaian', NULL, 2, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (3, 1, 'Memasak Makanan', NULL, 3, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (4, 1, 'Mengurus Taman', NULL, 4, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (5, 1, 'Mengelola Keuangan Rumah', NULL, 5, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (6, 2, 'Perawatan Bayi', NULL, 1, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (7, 2, 'Pendampingan Belajar', NULL, 2, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (8, 2, 'Kesehatan Anak', NULL, 3, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (9, 2, 'Nutrisi Anak', NULL, 4, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (10, 2, 'Pertumbuhan Perkembangan', NULL, 5, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (11, 3, 'Kesehatan Umum', NULL, 1, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (12, 3, 'Penanganan Penyakit Kronis', NULL, 2, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (13, 3, 'Mobilitas & Rehabilitasi', NULL, 3, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (14, 3, 'Nutrisi Lansia', NULL, 4, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (15, 3, 'Kesehatan Mental Lansia', NULL, 5, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (16, 4, 'Penanaman Tumbuhan', NULL, 1, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (17, 4, 'Perawatan Tanaman', NULL, 2, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (18, 4, 'Pemangkasan', NULL, 3, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (19, 4, 'Sistem Irigasi', NULL, 4, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (20, 4, 'Desain Taman', NULL, 5, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (21, 5, 'Berkendara Aman', NULL, 1, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (22, 5, 'Pengetahuan Rute', NULL, 2, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (23, 5, 'Perbaikan Mesin Dasar', NULL, 3, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (24, 5, 'Perawatan Kendaraan', NULL, 4, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');
INSERT INTO public.service_skills VALUES (25, 5, 'Protokol Keselamatan', NULL, 5, true, '2026-11-29 13:07:07', '2026-11-29 13:07:07');

INSERT INTO public.user_roles VALUES (1, 1, 1, NULL, NULL);
INSERT INTO public.user_roles VALUES (2, 2, 3, NULL, NULL);
INSERT INTO public.user_roles VALUES (3, 3, 3, NULL, NULL);
INSERT INTO public.user_roles VALUES (4, 4, 3, NULL, NULL);
INSERT INTO public.user_roles VALUES (5, 5, 2, NULL, NULL);
INSERT INTO public.user_roles VALUES (6, 6, 2, NULL, NULL);
INSERT INTO public.user_roles VALUES (7, 7, 3, NULL, NULL);
INSERT INTO public.user_roles VALUES (8, 8, 3, NULL, NULL);
INSERT INTO public.user_roles VALUES (9, 9, 3, NULL, NULL);
INSERT INTO public.user_roles VALUES (10, 10, 3, NULL, NULL);
INSERT INTO public.user_roles VALUES (11, 11, 3, '2026-11-29 13:17:25', '2026-11-29 13:17:25');
INSERT INTO public.user_roles VALUES (12, 12, 3, '2026-11-29 13:17:25', '2026-11-29 13:17:25');
INSERT INTO public.user_roles VALUES (13, 13, 2, '2026-11-29 13:17:25', '2026-11-29 13:17:25');

INSERT INTO public.users VALUES (1, 'Admin Pembantu', 'admin@pembantu.web.id', '2026-11-29 13:07:07', '$2y$12$OS4Ic6Xc2elGULjCgUkdY..bv32afEwcLKkcgEZdXpePo7uFtah6m', '081234567890', NULL, NULL, NULL, NULL, '2026-11-29 13:07:07', '2026-11-29 13:07:07', NULL, 'active');
INSERT INTO public.users VALUES (2, 'Anwar Abdullah', 'anwar@example.com', '2026-11-29 13:07:07', '$2y$12$DAajjtyy4zEmOgLQRW2oj.vKP7TCVsJB/DoiVawaSf511zqlH2snu', '082112345678', NULL, NULL, NULL, NULL, '2026-11-29 13:07:07', '2026-11-29 13:07:07', NULL, 'active');
INSERT INTO public.users VALUES (3, 'Siti Nurhaliza', 'siti@example.com', '2026-11-29 13:07:07', '$2y$12$YrJyEoYyBzsjBpE3ToxusutkCLLxtwWJ2KjHbW2elxwqjJSl8soFK', '083145678901', NULL, NULL, NULL, NULL, '2026-11-29 13:07:07', '2026-11-29 13:07:07', NULL, 'active');
INSERT INTO public.users VALUES (4, 'Ahmad Ridho', 'ahmad@example.com', '2026-11-29 13:07:08', '$2y$12$nAJ5XY49jkTcNHUxf8NQRuB9M7BuDJuLtkkF62b86V4o4r5KTa6pu', '081998765432', NULL, NULL, NULL, NULL, '2026-11-29 13:07:08', '2026-11-29 13:07:08', NULL, 'active');
INSERT INTO public.users VALUES (5, 'PT Jasa Profesional', 'agency1@example.com', '2026-11-29 13:07:08', '$2y$12$Hyqk8tZ0YO/WATzrZmuXguUmqtRUY5J9/d4w04Z45lZcYc2bU87Nm', '081512345678', NULL, NULL, NULL, NULL, '2026-11-29 13:07:08', '2026-11-29 13:07:08', NULL, 'active');
INSERT INTO public.users VALUES (6, 'CV Tenaga Kerja Indonesia', 'agency2@example.com', '2026-11-29 13:07:08', '$2y$12$FOHIs81GSWiS8TB0CNAG9e/8B9tvZWqZIeld6yIvCl7O70ZhCl2pS', '082623456789', NULL, NULL, NULL, NULL, '2026-11-29 13:07:08', '2026-11-29 13:07:08', NULL, 'active');
INSERT INTO public.users VALUES (7, 'Andi Wijaya', 'andi@example.com', '2026-11-29 13:07:08', '$2y$12$SaH5udlSZNGg0z8lzwBuguHs2lpsToOIQeusigr6Z85Twgmm/zTPa', '089123456789', NULL, NULL, NULL, NULL, '2026-11-29 13:07:08', '2026-11-29 13:07:08', NULL, 'active');
INSERT INTO public.users VALUES (8, 'Lisa Kusuma', 'lisa@example.com', '2026-11-29 13:07:09', '$2y$12$13TkjSqK8doPOY/ypvjN9.LU3s.a8g6Pou4i2sw7YY/Esg7ECgd4O', '088234567890', NULL, NULL, NULL, NULL, '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, 'active');
INSERT INTO public.users VALUES (9, 'Roni Hermawan', 'roni@example.com', '2026-11-29 13:07:09', '$2y$12$4kbbYKVizlegSgSIrqdF9e6M3KkWaMjMdt9y.E3DX.enY9CaklP9y', '087345678901', NULL, NULL, NULL, NULL, '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, 'active');
INSERT INTO public.users VALUES (10, 'Maya Rafsanjani', 'maya@example.com', '2026-11-29 13:07:09', '$2y$12$LWM/6Tn0mazTyAsyqTAnaeRi6.kaj0XwP4PFmd3BJlGY9b7ZWypg2', '085456789012', NULL, NULL, NULL, NULL, '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, 'active');
INSERT INTO public.users VALUES (11, 'Tanpa Telepon', 'tanpa.telepon@example.com', NULL, '$2y$12$DAajjtyy4zEmOgLQRW2oj.vKP7TCVsJB/DoiVawaSf511zqlH2snu', NULL, NULL, NULL, NULL, NULL, '2026-01-10 09:00:00', '2026-01-10 09:00:00', NULL, 'active');
INSERT INTO public.users VALUES (12, 'Telepon Ganda', 'Telepon.Ganda@Example.com', NULL, '$2y$12$DAajjtyy4zEmOgLQRW2oj.vKP7TCVsJB/DoiVawaSf511zqlH2snu', '0821-1234-5678', NULL, NULL, NULL, NULL, '2026-01-11 09:00:00', '2026-01-11 09:00:00', NULL, 'inactive');
INSERT INTO public.users VALUES (13, 'Agency Lama', 'agency.lama@example.com', NULL, '$2y$12$DAajjtyy4zEmOgLQRW2oj.vKP7TCVsJB/DoiVawaSf511zqlH2snu', '081300000013', NULL, NULL, NULL, NULL, '2026-01-12 09:00:00', '2026-01-12 09:00:00', NULL, 'active');

INSERT INTO public.worker_service_areas VALUES (1, 1, 1, 10, '2026-11-29 13:07:09', '2026-11-29 13:07:09', true, 0, '', true);
INSERT INTO public.worker_service_areas VALUES (2, 2, 2, 10, '2026-11-29 13:07:09', '2026-11-29 13:07:09', true, 0, '', true);
INSERT INTO public.worker_service_areas VALUES (3, 3, 3, 10, '2026-11-29 13:07:09', '2026-11-29 13:07:09', true, 0, '', true);
INSERT INTO public.worker_service_areas VALUES (4, 4, 4, 10, '2026-11-29 13:07:09', '2026-11-29 13:07:09', true, 0, '', true);
INSERT INTO public.worker_service_areas VALUES (5, 5, 5, 10, '2026-11-29 13:07:09', '2026-11-29 13:07:09', true, 0, '', true);
INSERT INTO public.worker_service_areas VALUES (6, 6, 6, 10, '2026-11-29 13:07:09', '2026-11-29 13:07:09', true, 0, '', true);
INSERT INTO public.worker_service_areas VALUES (7, 7, 7, 10, '2026-11-29 13:07:09', '2026-11-29 13:07:09', true, 0, '', true);
INSERT INTO public.worker_service_areas VALUES (8, 8, 8, 10, '2026-11-29 13:07:09', '2026-11-29 13:07:09', true, 0, '', true);
INSERT INTO public.worker_service_areas VALUES (9, 9, 9, 10, '2026-11-29 13:07:09', '2026-11-29 13:07:09', true, 0, '', true);
INSERT INTO public.worker_service_areas VALUES (10, 10, 10, 10, '2026-11-29 13:07:09', '2026-11-29 13:07:09', true, 0, '', true);

INSERT INTO public.worker_service_pricings VALUES (1, 1, 'monthly', 2650000, 1, 1, '', true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', true, 1, 2650000, '2026-10-29', NULL);
INSERT INTO public.worker_service_pricings VALUES (2, 2, 'monthly', 2750000, 1, 1, '', true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', true, 2, 2750000, '2026-10-29', NULL);
INSERT INTO public.worker_service_pricings VALUES (3, 3, 'monthly', 2500000, 1, 1, '', true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', true, 3, 2500000, '2026-10-29', NULL);
INSERT INTO public.worker_service_pricings VALUES (4, 4, 'monthly', 2650000, 1, 1, '', true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', true, 4, 2650000, '2026-10-29', NULL);
INSERT INTO public.worker_service_pricings VALUES (5, 5, 'monthly', 3000000, 1, 1, '', true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', true, 5, 3000000, '2026-10-29', NULL);
INSERT INTO public.worker_service_pricings VALUES (6, 6, 'monthly', 2850000, 1, 1, '', true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', true, 6, 2850000, '2026-10-29', NULL);
INSERT INTO public.worker_service_pricings VALUES (7, 7, 'monthly', 2950000, 1, 1, '', true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', true, 7, 2950000, '2026-10-29', NULL);
INSERT INTO public.worker_service_pricings VALUES (8, 8, 'monthly', 2950000, 1, 1, '', true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', true, 8, 2950000, '2026-10-29', NULL);
INSERT INTO public.worker_service_pricings VALUES (9, 9, 'monthly', 3100000, 1, 1, '', true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', true, 9, 3100000, '2026-10-29', NULL);
INSERT INTO public.worker_service_pricings VALUES (10, 10, 'monthly', 2850000, 1, 1, '', true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', true, 10, 2850000, '2026-10-29', NULL);
INSERT INTO public.worker_service_pricings VALUES (11, 3, 'project', 750000, 1, 1, NULL, true, '2026-11-29 13:17:25', '2026-11-29 13:17:25', false, 1, 0, NULL, NULL);
INSERT INTO public.worker_service_pricings VALUES (12, 3, 'daily', 150000, 1, 30, NULL, true, '2026-11-29 13:17:25', '2026-11-29 13:17:25', false, 2, 0, NULL, NULL);

INSERT INTO public.worker_skills VALUES (1, 1, 1, 'expert', 5, '2026-11-29 13:17:25', '2026-11-29 13:17:25', true, 0, NULL);
INSERT INTO public.worker_skills VALUES (2, 1, 2, 'intermediate', 3, '2026-11-29 13:17:25', '2026-11-29 13:17:25', false, 1, NULL);
INSERT INTO public.worker_skills VALUES (3, 3, 6, 'advanced', 4, '2026-11-29 13:17:25', '2026-11-29 13:17:25', true, 0, NULL);

INSERT INTO public.workers VALUES (3, 2, 2, 'Dewi Lestari', 'Baby sitter profesional, pengalaman merawat anak usia 0-5 tahun. Sabar dan telaten dalam mengurus anak. Bersertifikat first aid.', '083456789013', 'verified', '2025-10-19 15:40:41', NULL, 2, 4.90, 25, 38, true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, 'female', '2002-11-08', 'https://randomuser.me/api/portraits/women/32.jpg', 'available', 'WRK0003', true, 6);
INSERT INTO public.workers VALUES (4, 1, 4, 'Mahesa Wibowo', 'Tukang kebun profesional, ahli dalam merawat tanaman hias dan sayuran. Pengalaman 5 tahun di berbagai perumahan.', '084567890124', 'verified', '2025-04-19 15:40:41', NULL, 5, 4.60, 15, 32, true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, 'male', '2001-09-30', 'https://randomuser.me/api/portraits/men/68.jpg', 'available', 'WRK0004', true, 3);
INSERT INTO public.workers VALUES (5, 2, 3, 'Rina Amelia', 'Pengalaman 2 tahun sebagai pembantu rumah tangga dan baby sitter. Multitalent, dapat memasak, membersihkan, dan merawat anak.', '085678901235', 'verified', '2025-11-19 15:40:41', NULL, 2, 4.30, 8, 19, true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, 'female', '2002-04-18', 'https://randomuser.me/api/portraits/women/44.jpg', 'available', 'WRK0005', true, 1);
INSERT INTO public.workers VALUES (6, 1, 4, 'Muhammad Rizki', 'Tukang kebun dengan pengalaman 6 tahun. Mengenal baik semua urusan tanaman bunga dan tanaman hias. Disiplin dan dapat dipercaya.', '086789012346', 'verified', '2025-02-19 15:40:41', NULL, 6, 4.70, 22, 56, true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, 'male', '2000-12-25', 'https://randomuser.me/api/portraits/men/32.jpg', 'available', 'WRK0006', true, 1);
INSERT INTO public.workers VALUES (7, 2, 1, 'Fitri Handayani', 'Pembantu rumah tangga muda yang energik dan cepat belajar. Terampil dalam memasak masakan tradisional dan modern.', '087890123457', 'verified', '2025-12-19 15:40:41', NULL, 1, 4.20, 6, 12, true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, 'female', '2003-01-12', 'https://randomuser.me/api/portraits/women/28.jpg', 'available', 'WRK0007', true, 10);
INSERT INTO public.workers VALUES (8, 1, 4, 'Andi Wijaya', 'Tukang kebun dan maintenance rumah. Pengalaman 4 tahun dalam perawatan taman dan perbaikan kecil rumah tangga.', '088901234568', 'verified', '2025-09-19 15:40:41', NULL, 4, 4.40, 11, 26, true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, 'male', '2001-06-14', 'https://randomuser.me/api/portraits/men/75.jpg', 'available', 'WRK0008', true, 8);
INSERT INTO public.workers VALUES (9, 2, 2, 'Sri Wahyuni', 'Baby sitter senior dengan pengalaman 7 tahun. Ahli dalam mengurus anak berkebutuhan khusus dan mengajar anak usia dini.', '089012345679', 'verified', '2024-11-19 15:40:41', NULL, 7, 4.90, 35, 72, true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, 'female', '2002-08-07', 'https://randomuser.me/api/portraits/women/52.jpg', 'available', 'WRK0009', true, 9);
INSERT INTO public.workers VALUES (11, 1, 1, 'Pekerja Terhapus', NULL, NULL, 'verified', NULL, NULL, 2, 0.00, 0, 0, true, '2026-11-29 13:17:25', '2026-11-29 13:17:25', '2026-11-29 13:17:25', NULL, NULL, NULL, 'available', 'WRK0011', true, NULL);
INSERT INTO public.workers VALUES (12, 3, 1, 'Pekerja Agency Tutup', NULL, NULL, 'verified', NULL, NULL, 2, 0.00, 0, 0, true, '2026-11-29 13:17:25', '2026-11-29 13:17:25', NULL, NULL, NULL, NULL, 'available', NULL, true, NULL);
INSERT INTO public.workers VALUES (1, 1, 1, 'Siti Demina', 'Pengalaman 3 tahun sebagai pembantu rumah tangga. Terampil dalam memasak masakan Indonesia dan membersihkan rumah. Ramah dan dapat diandalkan.', '081234567891', 'verified', '2025-08-19 15:40:41', NULL, 3, 4.50, 12, 28, true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, 'female', '2001-03-15', 'workers/1700000000_abcdEFGH.jpg', 'available', 'WRK0001', true, 7);
INSERT INTO public.workers VALUES (2, 2, 5, 'Ahmad Fadli Rahman', 'Supir berpengalaman 4 tahun, menguasai area Jabodetabek. Bersih dan rapi dalam menjaga kendaraan. Memiliki SIM A aktif.', '082345678902', 'verified', '2025-06-19 15:40:41', NULL, 4, 4.80, 18, 45, true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, 'male', '2000-07-22', 'workers/1700000001_missing0.jpg', 'available', 'WRK0002', true, 5);
INSERT INTO public.workers VALUES (10, 1, 5, 'Eko Prasetyo', 'Supir dan helper rumah tangga. Pengalaman 3 tahun, dapat mengemudikan mobil manual dan matic. Bantu pekerjaan rumah lainnya.', '089123456780', 'verified', '2025-07-19 15:40:41', NULL, 3, 4.10, 9, 21, true, '2026-11-29 13:07:09', '2026-11-29 13:07:09', NULL, 'male', '2000-10-19', 'https://randomuser.me/api/portraits/men/47.jpg', 'available', NULL, true, 5);

SELECT pg_catalog.setval('public.agencies_id_seq', 3, true);

SELECT pg_catalog.setval('public.audit_logs_id_seq', 1, false);

SELECT pg_catalog.setval('public.bank_accounts_id_seq', 6, true);

SELECT pg_catalog.setval('public.contracts_id_seq', 2, true);

SELECT pg_catalog.setval('public.dispute_evidences_id_seq', 2, true);

SELECT pg_catalog.setval('public.disputes_id_seq', 2, true);

SELECT pg_catalog.setval('public.escrow_holds_id_seq', 1, false);

SELECT pg_catalog.setval('public.locations_id_seq', 10, true);

SELECT pg_catalog.setval('public.migrations_id_seq', 48, true);

SELECT pg_catalog.setval('public.order_events_id_seq', 1, false);

SELECT pg_catalog.setval('public.orders_id_seq', 3, true);

SELECT pg_catalog.setval('public.payment_attempts_id_seq', 6, true);

SELECT pg_catalog.setval('public.payments_id_seq', 3, true);

SELECT pg_catalog.setval('public.payouts_id_seq', 2, true);

SELECT pg_catalog.setval('public.refunds_id_seq', 4, true);

SELECT pg_catalog.setval('public.reviews_id_seq', 1, false);

SELECT pg_catalog.setval('public.roles_id_seq', 3, true);

SELECT pg_catalog.setval('public.service_categories_id_seq', 5, true);

SELECT pg_catalog.setval('public.service_skills_id_seq', 25, true);

SELECT pg_catalog.setval('public.user_roles_id_seq', 13, true);

SELECT pg_catalog.setval('public.users_id_seq', 13, true);

SELECT pg_catalog.setval('public.wallet_ledgers_id_seq', 1, false);

SELECT pg_catalog.setval('public.worker_documents_id_seq', 1, false);

SELECT pg_catalog.setval('public.worker_service_areas_id_seq', 10, true);

SELECT pg_catalog.setval('public.worker_service_pricings_id_seq', 12, true);

SELECT pg_catalog.setval('public.worker_skills_id_seq', 3, true);

SELECT pg_catalog.setval('public.workers_id_seq', 12, true);

ALTER TABLE ONLY public.agencies
    ADD CONSTRAINT agencies_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.agencies
    ADD CONSTRAINT agencies_user_id_unique UNIQUE (user_id);

ALTER TABLE ONLY public.audit_logs
    ADD CONSTRAINT audit_logs_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.bank_accounts
    ADD CONSTRAINT bank_accounts_owner_type_owner_id_account_no_unique UNIQUE (owner_type, owner_id, account_no);

ALTER TABLE ONLY public.bank_accounts
    ADD CONSTRAINT bank_accounts_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.contracts
    ADD CONSTRAINT contracts_contract_no_unique UNIQUE (contract_no);

ALTER TABLE ONLY public.contracts
    ADD CONSTRAINT contracts_order_id_unique UNIQUE (order_id);

ALTER TABLE ONLY public.contracts
    ADD CONSTRAINT contracts_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.dispute_evidences
    ADD CONSTRAINT dispute_evidences_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.disputes
    ADD CONSTRAINT disputes_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.escrow_holds
    ADD CONSTRAINT escrow_holds_order_id_unique UNIQUE (order_id);

ALTER TABLE ONLY public.escrow_holds
    ADD CONSTRAINT escrow_holds_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.locations
    ADD CONSTRAINT locations_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.locations
    ADD CONSTRAINT locations_slug_unique UNIQUE (slug);

ALTER TABLE ONLY public.notifications
    ADD CONSTRAINT notifications_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.order_events
    ADD CONSTRAINT order_events_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.orders
    ADD CONSTRAINT orders_code_unique UNIQUE (code);

ALTER TABLE ONLY public.orders
    ADD CONSTRAINT orders_contract_id_unique UNIQUE (contract_id);

ALTER TABLE ONLY public.orders
    ADD CONSTRAINT orders_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.payment_attempts
    ADD CONSTRAINT payment_attempts_midtrans_order_id_unique UNIQUE (midtrans_order_id);

ALTER TABLE ONLY public.payment_attempts
    ADD CONSTRAINT payment_attempts_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.payment_attempts
    ADD CONSTRAINT payment_attempts_transaction_id_unique UNIQUE (transaction_id);

ALTER TABLE ONLY public.payments
    ADD CONSTRAINT payments_midtrans_order_id_unique UNIQUE (midtrans_order_id);

ALTER TABLE ONLY public.payments
    ADD CONSTRAINT payments_order_id_unique UNIQUE (order_id);

ALTER TABLE ONLY public.payments
    ADD CONSTRAINT payments_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.payments
    ADD CONSTRAINT payments_transaction_id_unique UNIQUE (transaction_id);

ALTER TABLE ONLY public.payouts
    ADD CONSTRAINT payouts_order_id_unique UNIQUE (order_id);

ALTER TABLE ONLY public.payouts
    ADD CONSTRAINT payouts_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.refunds
    ADD CONSTRAINT refunds_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.reviews
    ADD CONSTRAINT reviews_order_id_unique UNIQUE (order_id);

ALTER TABLE ONLY public.reviews
    ADD CONSTRAINT reviews_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.roles
    ADD CONSTRAINT roles_name_unique UNIQUE (name);

ALTER TABLE ONLY public.roles
    ADD CONSTRAINT roles_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.service_categories
    ADD CONSTRAINT service_categories_code_unique UNIQUE (code);

ALTER TABLE ONLY public.service_categories
    ADD CONSTRAINT service_categories_name_unique UNIQUE (name);

ALTER TABLE ONLY public.service_categories
    ADD CONSTRAINT service_categories_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.service_categories
    ADD CONSTRAINT service_categories_slug_unique UNIQUE (slug);

ALTER TABLE ONLY public.service_skills
    ADD CONSTRAINT service_skills_category_id_name_unique UNIQUE (category_id, name);

ALTER TABLE ONLY public.service_skills
    ADD CONSTRAINT service_skills_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.user_roles
    ADD CONSTRAINT user_roles_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.user_roles
    ADD CONSTRAINT user_roles_user_id_role_id_unique UNIQUE (user_id, role_id);

ALTER TABLE ONLY public.users
    ADD CONSTRAINT users_email_unique UNIQUE (email);

ALTER TABLE ONLY public.users
    ADD CONSTRAINT users_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.wallet_ledgers
    ADD CONSTRAINT wallet_ledgers_entry_key_unique UNIQUE (entry_key);

ALTER TABLE ONLY public.wallet_ledgers
    ADD CONSTRAINT wallet_ledgers_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.worker_documents
    ADD CONSTRAINT worker_documents_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.worker_documents
    ADD CONSTRAINT worker_documents_worker_id_document_type_unique UNIQUE (worker_id, document_type);

ALTER TABLE ONLY public.worker_service_areas
    ADD CONSTRAINT worker_service_areas_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.worker_service_areas
    ADD CONSTRAINT worker_service_areas_worker_id_location_id_unique UNIQUE (worker_id, location_id);

ALTER TABLE ONLY public.worker_service_pricings
    ADD CONSTRAINT worker_service_pricings_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.worker_skills
    ADD CONSTRAINT worker_skills_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.worker_skills
    ADD CONSTRAINT worker_skills_worker_id_skill_id_unique UNIQUE (worker_id, skill_id);

ALTER TABLE ONLY public.workers
    ADD CONSTRAINT workers_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.workers
    ADD CONSTRAINT workers_public_id_unique UNIQUE (public_id);

CREATE INDEX agencies_created_at_index ON public.agencies USING btree (created_at);

CREATE INDEX agencies_location_id_index ON public.agencies USING btree (location_id);

CREATE INDEX agencies_verification_status_index ON public.agencies USING btree (verification_status);

CREATE INDEX audit_logs_actor_user_id_index ON public.audit_logs USING btree (actor_user_id);

CREATE INDEX audit_logs_created_at_index ON public.audit_logs USING btree (created_at);

CREATE INDEX audit_logs_model_type_model_id_index ON public.audit_logs USING btree (model_type, model_id);

CREATE INDEX bank_accounts_owner_type_owner_id_index ON public.bank_accounts USING btree (owner_type, owner_id);

CREATE INDEX bank_accounts_verified_status_index ON public.bank_accounts USING btree (verified_status);

CREATE INDEX contracts_order_id_index ON public.contracts USING btree (order_id);

CREATE INDEX contracts_status_index ON public.contracts USING btree (status);

CREATE INDEX dispute_evidences_dispute_id_index ON public.dispute_evidences USING btree (dispute_id);

CREATE INDEX disputes_created_at_index ON public.disputes USING btree (created_at);

CREATE INDEX disputes_order_id_index ON public.disputes USING btree (order_id);

CREATE INDEX disputes_status_index ON public.disputes USING btree (status);

CREATE INDEX escrow_holds_order_id_index ON public.escrow_holds USING btree (order_id);

CREATE INDEX escrow_holds_status_index ON public.escrow_holds USING btree (status);

CREATE INDEX locations_city_index ON public.locations USING btree (city);

CREATE INDEX notifications_notifiable_type_notifiable_id_index ON public.notifications USING btree (notifiable_type, notifiable_id);

CREATE INDEX notifications_notifiable_type_notifiable_id_read_at_index ON public.notifications USING btree (notifiable_type, notifiable_id, read_at);

CREATE INDEX order_events_created_at_index ON public.order_events USING btree (created_at);

CREATE INDEX order_events_event_type_index ON public.order_events USING btree (event_type);

CREATE INDEX order_events_order_id_index ON public.order_events USING btree (order_id);

CREATE INDEX orders_agency_id_status_index ON public.orders USING btree (agency_id, status);

CREATE INDEX orders_created_at_index ON public.orders USING btree (created_at);

CREATE INDEX orders_status_index ON public.orders USING btree (status);

CREATE INDEX orders_visitor_user_id_created_at_index ON public.orders USING btree (visitor_user_id, created_at);

CREATE INDEX orders_worker_id_status_index ON public.orders USING btree (worker_id, status);

CREATE INDEX payment_attempts_midtrans_order_id_index ON public.payment_attempts USING btree (midtrans_order_id);

CREATE INDEX payment_attempts_order_id_index ON public.payment_attempts USING btree (order_id);

CREATE INDEX payment_attempts_status_index ON public.payment_attempts USING btree (status);

CREATE INDEX payment_attempts_transaction_id_index ON public.payment_attempts USING btree (transaction_id);

CREATE INDEX payments_created_at_index ON public.payments USING btree (created_at);

CREATE INDEX payments_order_id_index ON public.payments USING btree (order_id);

CREATE INDEX payments_status_index ON public.payments USING btree (status);

CREATE INDEX payouts_agency_id_index ON public.payouts USING btree (agency_id);

CREATE INDEX payouts_order_id_index ON public.payouts USING btree (order_id);

CREATE INDEX payouts_status_index ON public.payouts USING btree (status);

CREATE INDEX refunds_created_at_index ON public.refunds USING btree (created_at);

CREATE INDEX refunds_order_id_index ON public.refunds USING btree (order_id);

CREATE INDEX refunds_status_index ON public.refunds USING btree (status);

CREATE INDEX reviews_order_id_index ON public.reviews USING btree (order_id);

CREATE INDEX reviews_reviewed_worker_id_index ON public.reviews USING btree (reviewed_worker_id);

CREATE INDEX service_categories_is_active_index ON public.service_categories USING btree (is_active);

CREATE INDEX service_skills_category_id_index ON public.service_skills USING btree (category_id);

CREATE INDEX user_roles_user_id_index ON public.user_roles USING btree (user_id);

CREATE INDEX users_created_at_index ON public.users USING btree (created_at);

CREATE INDEX users_email_index ON public.users USING btree (email);

CREATE INDEX users_status_index ON public.users USING btree (status);

CREATE INDEX wallet_ledgers_created_at_index ON public.wallet_ledgers USING btree (created_at);

CREATE INDEX wallet_ledgers_credit_account_index ON public.wallet_ledgers USING btree (credit_account);

CREATE INDEX wallet_ledgers_debit_account_index ON public.wallet_ledgers USING btree (debit_account);

CREATE INDEX wallet_ledgers_ref_type_ref_id_index ON public.wallet_ledgers USING btree (ref_type, ref_id);

CREATE INDEX worker_documents_document_type_index ON public.worker_documents USING btree (document_type);

CREATE INDEX worker_documents_worker_id_index ON public.worker_documents USING btree (worker_id);

CREATE INDEX worker_service_areas_location_id_index ON public.worker_service_areas USING btree (location_id);

CREATE INDEX worker_service_areas_location_id_is_active_index ON public.worker_service_areas USING btree (location_id, is_active);

CREATE INDEX worker_service_areas_worker_id_index ON public.worker_service_areas USING btree (worker_id);

CREATE INDEX worker_service_areas_worker_id_is_primary_index ON public.worker_service_areas USING btree (worker_id, is_primary);

CREATE INDEX worker_service_pricings_effective_date_expiry_date_index ON public.worker_service_pricings USING btree (effective_date, expiry_date);

CREATE INDEX worker_service_pricings_is_active_index ON public.worker_service_pricings USING btree (is_active);

CREATE INDEX worker_service_pricings_pricing_type_is_active_index ON public.worker_service_pricings USING btree (pricing_type, is_active);

CREATE INDEX worker_service_pricings_worker_id_index ON public.worker_service_pricings USING btree (worker_id);

CREATE INDEX worker_service_pricings_worker_id_is_default_index ON public.worker_service_pricings USING btree (worker_id, is_default);

CREATE INDEX worker_skills_skill_id_proficiency_level_index ON public.worker_skills USING btree (skill_id, proficiency_level);

CREATE INDEX worker_skills_worker_id_index ON public.worker_skills USING btree (worker_id);

CREATE INDEX worker_skills_worker_id_is_primary_index ON public.worker_skills USING btree (worker_id, is_primary);

CREATE INDEX workers_agency_id_index ON public.workers USING btree (agency_id);

CREATE INDEX workers_availability_status_index ON public.workers USING btree (availability_status);

CREATE INDEX workers_category_id_index ON public.workers USING btree (category_id);

CREATE INDEX workers_is_available_index ON public.workers USING btree (is_available);

CREATE INDEX workers_location_id_index ON public.workers USING btree (location_id);

CREATE INDEX workers_rating_index ON public.workers USING btree (rating);

CREATE INDEX workers_verification_status_index ON public.workers USING btree (verification_status);

ALTER TABLE ONLY public.agencies
    ADD CONSTRAINT agencies_location_id_foreign FOREIGN KEY (location_id) REFERENCES public.locations(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.agencies
    ADD CONSTRAINT agencies_primary_bank_account_id_foreign FOREIGN KEY (primary_bank_account_id) REFERENCES public.bank_accounts(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.agencies
    ADD CONSTRAINT agencies_user_id_foreign FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.contracts
    ADD CONSTRAINT contracts_location_id_foreign FOREIGN KEY (location_id) REFERENCES public.locations(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.contracts
    ADD CONSTRAINT contracts_order_id_foreign FOREIGN KEY (order_id) REFERENCES public.orders(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.dispute_evidences
    ADD CONSTRAINT dispute_evidences_dispute_id_foreign FOREIGN KEY (dispute_id) REFERENCES public.disputes(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.disputes
    ADD CONSTRAINT disputes_opened_by_user_id_foreign FOREIGN KEY (opened_by_user_id) REFERENCES public.users(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.disputes
    ADD CONSTRAINT disputes_order_id_foreign FOREIGN KEY (order_id) REFERENCES public.orders(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.disputes
    ADD CONSTRAINT disputes_resolved_by_user_id_foreign FOREIGN KEY (resolved_by_user_id) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.escrow_holds
    ADD CONSTRAINT escrow_holds_order_id_foreign FOREIGN KEY (order_id) REFERENCES public.orders(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.order_events
    ADD CONSTRAINT order_events_order_id_foreign FOREIGN KEY (order_id) REFERENCES public.orders(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.orders
    ADD CONSTRAINT orders_agency_id_foreign FOREIGN KEY (agency_id) REFERENCES public.agencies(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.orders
    ADD CONSTRAINT orders_category_id_foreign FOREIGN KEY (category_id) REFERENCES public.service_categories(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.orders
    ADD CONSTRAINT orders_visitor_user_id_foreign FOREIGN KEY (visitor_user_id) REFERENCES public.users(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.orders
    ADD CONSTRAINT orders_worker_id_foreign FOREIGN KEY (worker_id) REFERENCES public.workers(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.payment_attempts
    ADD CONSTRAINT payment_attempts_order_id_foreign FOREIGN KEY (order_id) REFERENCES public.orders(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.payments
    ADD CONSTRAINT payments_order_id_foreign FOREIGN KEY (order_id) REFERENCES public.orders(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.payouts
    ADD CONSTRAINT payouts_agency_id_foreign FOREIGN KEY (agency_id) REFERENCES public.agencies(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.payouts
    ADD CONSTRAINT payouts_bank_account_id_foreign FOREIGN KEY (bank_account_id) REFERENCES public.bank_accounts(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.payouts
    ADD CONSTRAINT payouts_order_id_foreign FOREIGN KEY (order_id) REFERENCES public.orders(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.payouts
    ADD CONSTRAINT payouts_verified_by_admin_user_id_foreign FOREIGN KEY (verified_by_admin_user_id) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.refunds
    ADD CONSTRAINT refunds_bank_account_id_foreign FOREIGN KEY (bank_account_id) REFERENCES public.bank_accounts(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.refunds
    ADD CONSTRAINT refunds_order_id_foreign FOREIGN KEY (order_id) REFERENCES public.orders(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.refunds
    ADD CONSTRAINT refunds_verified_by_admin_user_id_foreign FOREIGN KEY (verified_by_admin_user_id) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.reviews
    ADD CONSTRAINT reviews_order_id_foreign FOREIGN KEY (order_id) REFERENCES public.orders(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.reviews
    ADD CONSTRAINT reviews_reviewed_worker_id_foreign FOREIGN KEY (reviewed_worker_id) REFERENCES public.workers(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.reviews
    ADD CONSTRAINT reviews_reviewer_user_id_foreign FOREIGN KEY (reviewer_user_id) REFERENCES public.users(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.service_skills
    ADD CONSTRAINT service_skills_category_id_foreign FOREIGN KEY (category_id) REFERENCES public.service_categories(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.user_roles
    ADD CONSTRAINT user_roles_role_id_foreign FOREIGN KEY (role_id) REFERENCES public.roles(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.user_roles
    ADD CONSTRAINT user_roles_user_id_foreign FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.users
    ADD CONSTRAINT users_primary_bank_account_id_foreign FOREIGN KEY (primary_bank_account_id) REFERENCES public.bank_accounts(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.worker_documents
    ADD CONSTRAINT worker_documents_worker_id_foreign FOREIGN KEY (worker_id) REFERENCES public.workers(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.worker_service_areas
    ADD CONSTRAINT worker_service_areas_location_id_foreign FOREIGN KEY (location_id) REFERENCES public.locations(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.worker_service_areas
    ADD CONSTRAINT worker_service_areas_worker_id_foreign FOREIGN KEY (worker_id) REFERENCES public.workers(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.worker_service_pricings
    ADD CONSTRAINT worker_service_pricings_worker_id_foreign FOREIGN KEY (worker_id) REFERENCES public.workers(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.worker_skills
    ADD CONSTRAINT worker_skills_skill_id_foreign FOREIGN KEY (skill_id) REFERENCES public.service_skills(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.worker_skills
    ADD CONSTRAINT worker_skills_worker_id_foreign FOREIGN KEY (worker_id) REFERENCES public.workers(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.workers
    ADD CONSTRAINT workers_agency_id_foreign FOREIGN KEY (agency_id) REFERENCES public.agencies(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.workers
    ADD CONSTRAINT workers_category_id_foreign FOREIGN KEY (category_id) REFERENCES public.service_categories(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.workers
    ADD CONSTRAINT workers_location_id_foreign FOREIGN KEY (location_id) REFERENCES public.locations(id) ON DELETE SET NULL;

