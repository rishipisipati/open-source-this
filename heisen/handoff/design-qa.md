# Design QA: open items (ranked)
Screens shot at 1440/390, dark+light, on seeded data. No horizontal page overflow found at 390.
1. Test detail: Evidence pairs lists all 13 cards; spec says 5 then "Show all N". Long page, proof pushes failure groups far down.
2. Test detail 390: quarantine panel is a sticky bar (ok) but panel is also reachable only via bar; owner select sits far below fold.
3. Overview: matrix 390 shows ~20 runs as spec; simulator sits below the matrix after a very long scroll. Consider collapsing matrix to top 10 rows with "Show all".
4. Quarantine table needs ~1190px at 1440 (reason/test ellipsized at 180/280px). Below ~1100px it scrolls inside its card; a stacked layout at <1024 would be cleaner.
5. Run drawer: failed-test message is single-line truncated; full text only via title tooltip.
6. Sidebar/iPad rail (640-1023px) not screenshotted (out of scope for this pass).
