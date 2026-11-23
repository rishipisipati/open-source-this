//! Integration tests: every endpoint has happy-path and error-path coverage against a real Postgres
//! (`#[sqlx::test]` creates a fresh database per test from DATABASE_URL).

mod access;
mod agents_audit;
mod auth_meta;
mod common;
mod contract;
mod items;
mod reach_policy;
