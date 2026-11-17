-- Default district settings and tier cuts so a fresh install works before any seed.
INSERT INTO settings (id, district_name) VALUES (1, 'My District') ON CONFLICT (id) DO NOTHING;
INSERT INTO tier_cuts (grade, season)
SELECT g, s FROM generate_series(0, 6) AS g, unnest(ARRAY['fall', 'winter', 'spring']) AS s
ON CONFLICT (grade, season) DO NOTHING;
