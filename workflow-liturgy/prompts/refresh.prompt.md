# Refresh the liturgy index

Copy this file into the repo where you work. Run it in that harness.

The `reference/` folder is a sample. Read it. Do not write in it.

## Steps

1. Read `rules/harness-map.tsv`.
   Why: The harness row names the roots. One fixed path will miss a skill.

2. Select the row for the harness you are running.
   Why: Each harness keeps its skills in its own roots.

3. Resolve every root named in that install rule.
   Why: A rule can name more than one root. Search each root.

4. Walk each root from its top directory.
   Why: A skill can sit in a nested folder.

5. Follow each symlink to its target.
   Why: An installed skill is often a link to the real file.

6. Skip a file whose name ends in `.bak`.
   Why: A backup is an old copy. Leave it out of the index.

7. Skip a directory named `reference`.
   Why: That folder is the sample. A refresh must leave it unchanged.

8. Open each `SKILL.md` you find.
   Why: The file is the skill. The folder name can be wrong.

9. Read the `name` field.
   Why: The route uses that name as the skill id.

10. Read the `description` field.
    Why: The harness matches the intent to that description.

11. Set `triggers` to the skill id.
    Why: A shared word in two descriptions would make one intent match two skills.

12. Add one extra trigger token only when no other skill uses it.
    Why: The check flags a trigger that two skill ids share.

13. Hash the file bytes with SHA-256.
    Why: The hash shows when an installed copy and a pinned copy differ.

14. Write one index row for the installed copy.
    Why: The index is the list the harness reads first.

15. Write one more index row when the repo has a pinned copy of that skill.
    Why: The two copies can differ. Keep both rows.

16. Keep each index row whose `source` is `reference`.
    Why: The sample rows are the baseline. A refresh must keep them.

17. Add one guard row when the skill id is absent from the old index and from `rules/guards.tsv`.
    Why: A skill already in the index already has a route, and a second row would change a stable file.

18. Set `origin` to `refresh` on that new row.
    Why: The next run can see that a refresh added the row.

19. Set `status` to `active` on that new row.
    Why: An active row is one the walk may load.

20. Set `precondition` to `seen` on that new row.
    Why: The skill was found on disk. A person can replace the precondition later.

21. Set `status` to `removed` on a rules row that names a missing skill id.
    Why: The missing skill stays visible. The row remains in the file.

22. Set `status` back to `active` when that skill id is on disk again.
    Why: A returned skill can be loaded. The same row is reused.

23. Keep every existing rules row in its file.
    Why: A deleted row hides a hand edit and hides a removal.

24. Leave a row whose `origin` is `hand` unchanged.
    Why: A hand edit is a decision. A refresh must keep that decision.

25. Write `index/skills.tsv` and the rules files you changed.
    Why: The next run reads those files.

26. Run steps 1 through 25 again when no skill file has changed.
    Why: The second result must match the first. A drift means the steps are unstable.

27. Print the diff of `index/skills.tsv` and the rules files.
    Why: A person needs to see added rows and rows marked removed.

28. Treat a non-empty second diff as a failed refresh.
    Why: A second run with no new skill file must match the first run.

29. Write one route record as one JSON object when you choose a route.
    Why: Ensembly stores that object in its memory layer.

30. Copy the record fields from `rules/schema.json` into that object.
    Why: A stable shape is what the memory layer can keep.

31. Set `host` to `laptop-1`, `laptop-2`, or `mac-mini`.
    Why: The record uses a host alias. A real host name stays out of the file.

32. Set `retries` to 0, 1, or 2.
    Why: The walk may retry a failed precondition twice. The third failure stops the walk.

## Done when

- `index/skills.tsv` has one row per skill id for each source you found.
- A second run with no file change prints an empty diff.
- `reference/` has the same files as before the run.
- A row whose `origin` is `hand` is still present and unchanged.
- The route record uses a host alias and a retry count of at most 2.
