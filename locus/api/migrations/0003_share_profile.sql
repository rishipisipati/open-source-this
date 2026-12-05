-- 0003 (C2): assessment profile of a share link. A setting, not part of the link: turning sharing
-- off keeps it. Shape = openapi AssessmentProfile (validated in Rust; shape-checked here).
-- No index: read only by primary key or together with share_slug (graphs_share_slug_uq).
ALTER TABLE graphs
    ADD COLUMN share_profile jsonb NOT NULL DEFAULT '{"mode": "view", "disabled": []}'
        CONSTRAINT graphs_share_profile_shape CHECK (
            jsonb_typeof(share_profile) = 'object'
            AND share_profile ->> 'mode' IN ('view', 'explore')
            AND jsonb_typeof(share_profile -> 'disabled') = 'array'
            AND jsonb_array_length(share_profile -> 'disabled') <= 5);

-- Round 2 also fixed curve simplification (parametric arcs were drawn with too few vertices):
-- drop cached thumbnails so they are re-rendered lazily on the next library view.
UPDATE graphs SET thumbnail_svg = NULL, thumbnail_revision = NULL WHERE thumbnail_svg IS NOT NULL;
