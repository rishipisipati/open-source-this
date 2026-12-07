# Contract changes / lead decisions (approved by lead)

1. (freeze) License in openapi.yaml = MIT.
2. Policy-created quarantines may have NULL owner (test has none). UI shows a "needs owner" badge; Quarantine screen sorts unowned first. Manual quarantine still requires owner.
3. Saved policy does NOT auto-apply on ingest in v1 (apply is explicit, one-shot).
4. No ingest-token revoke endpoint in v1.
5. GitHub Actions snippet uses `${{ github.head_ref || github.ref_name }}` for X-Heisen-Branch.
