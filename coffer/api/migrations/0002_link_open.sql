-- C1 (contract change, lead-approved 2026-11-20): GET /api/s/{token} audits `link.open`.
ALTER TABLE audit_events DROP CONSTRAINT audit_events_action_check;
ALTER TABLE audit_events ADD CONSTRAINT audit_events_action_check CHECK (action IN (
    'auth.login', 'auth.login_failed', 'auth.logout',
    'item.upload', 'item.create_folder', 'item.rename', 'item.trash', 'item.download',
    'grant.create', 'grant.update', 'grant.delete',
    'label.set', 'label.clear', 'label_rule.update',
    'link.create', 'link.revoke', 'link.open', 'access.blocked',
    'agent.create', 'agent.query', 'source.scan'));
