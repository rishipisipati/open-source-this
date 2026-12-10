-- 0003: starter problem templates (3 per workspace). Every install needs them, demo or not.
-- skill_ids are what the engine derives from the ideal paths of the seed-1 preview; the integration
-- test `starter_templates_match_engine` keeps them in sync. Problems keep their own text if edited.
INSERT INTO templates (workspace_id, pattern, params, derived, solution_min, solution_max, skill_ids)
SELECT w.id, t.pattern, t.params::jsonb, t.derived, t.smin, t.smax, t.skills::bigint[]
FROM (VALUES
    ('one_step', 'x + {b} = {c}', '[{"name": "b", "min": -20, "max": 20, "nonzero": true}, {"name": "c", "min": -100, "max": 100, "nonzero": false}]', 'c', -15, 15, '{1}', 1),
    ('one_step', '{a}x = {c}', '[{"name": "a", "min": 2, "max": 12, "nonzero": true}, {"name": "c", "min": -150, "max": 150, "nonzero": false}]', 'c', -12, 12, '{2}', 2),
    ('one_step', '{c} = {a}x', '[{"name": "a", "min": -12, "max": -2, "nonzero": true}, {"name": "c", "min": -150, "max": 150, "nonzero": false}]', 'c', -12, 12, '{3}', 3),
    ('two_step', '{a}x + {b} = {c}', '[{"name": "a", "min": 2, "max": 9, "nonzero": true}, {"name": "b", "min": -20, "max": 20, "nonzero": true}, {"name": "c", "min": -200, "max": 200, "nonzero": false}]', 'c', -10, 10, '{1,2}', 4),
    ('two_step', '{a}x - {b} = {c}', '[{"name": "a", "min": -9, "max": -2, "nonzero": true}, {"name": "b", "min": 1, "max": 20, "nonzero": true}, {"name": "c", "min": -200, "max": 200, "nonzero": false}]', 'c', -10, 10, '{1,3}', 5),
    ('two_step', 'x/{a} + {b} = {c}', '[{"name": "a", "min": 2, "max": 6, "nonzero": true}, {"name": "b", "min": -10, "max": 10, "nonzero": true}, {"name": "c", "min": -100, "max": 100, "nonzero": false}]', 'c', -30, 30, '{1,2}', 6),
    ('distributive', '{a}(x + {b}) = {c}', '[{"name": "a", "min": 2, "max": 9, "nonzero": true}, {"name": "b", "min": -9, "max": 9, "nonzero": true}, {"name": "c", "min": -200, "max": 200, "nonzero": false}]', 'c', -10, 10, '{1,2,4}', 7),
    ('distributive', '{a}(x + {b}) + {d}x = {c}', '[{"name": "a", "min": 2, "max": 6, "nonzero": true}, {"name": "b", "min": -9, "max": 9, "nonzero": true}, {"name": "d", "min": 1, "max": 5, "nonzero": true}, {"name": "c", "min": -300, "max": 300, "nonzero": false}]', 'c', -10, 10, '{1,2,4,5}', 8),
    ('distributive', '{a} - (x + {b}) = {c}', '[{"name": "a", "min": 1, "max": 20, "nonzero": true}, {"name": "b", "min": -9, "max": 9, "nonzero": true}, {"name": "c", "min": -100, "max": 100, "nonzero": false}]', 'c', -10, 10, '{1,3,4,5}', 9),
    ('both_sides', '{a}x + {b} = {d}x + {c}', '[{"name": "a", "min": 2, "max": 9, "nonzero": true}, {"name": "b", "min": -20, "max": 20, "nonzero": true}, {"name": "d", "min": 1, "max": 9, "nonzero": true}, {"name": "c", "min": -200, "max": 200, "nonzero": false}]', 'c', -10, 10, '{1,2,6}', 10),
    ('both_sides', '{a}x - {b} = {c} - {d}x', '[{"name": "a", "min": 2, "max": 8, "nonzero": true}, {"name": "b", "min": 1, "max": 20, "nonzero": true}, {"name": "d", "min": 1, "max": 8, "nonzero": true}, {"name": "c", "min": -200, "max": 200, "nonzero": false}]', 'c', -10, 10, '{1,2,6}', 11),
    ('both_sides', '{a}(x + {b}) = {d}x + {c}', '[{"name": "a", "min": 2, "max": 6, "nonzero": true}, {"name": "b", "min": -9, "max": 9, "nonzero": true}, {"name": "d", "min": 1, "max": 9, "nonzero": true}, {"name": "c", "min": -300, "max": 300, "nonzero": false}]', 'c', -10, 10, '{1,2,4,6}', 12)
) AS t (ws, pattern, params, derived, smin, smax, skills, ord)
JOIN workspaces w ON w.code = t.ws
ORDER BY t.ord;
