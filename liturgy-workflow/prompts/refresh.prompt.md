# Refresh the liturgy index

Copy this file into the repo where you work. Run it in that harness.

The command writes the user layer. You do not edit an installed skill. You do not edit the committed tables under `index/` or `rules/`.

The default user layer is `user/`. Pass `--user-dir <path>` or set `LITURGY_USER_DIR` to use another directory. `--user-dir` wins.

The `reference/` folder holds the default `liturgy-workflow` skill. Read it. Do not write in it.

## Steps

1. Read `rules/harness-map.tsv`.
   Why: The harness row names the roots. One fixed path will miss a skill.

2. Read `rules/active-work.tsv`.
   Why: Those rows are the work a skill must fit.

3. Resolve every root named in the install rule.
   Why: A rule can name user skills, bot skills, and the plugin cache.

4. Include marketplace plugins that sit in the plugin cache.
   Why: A useful skill can come from a marketplace plugin.

5. Give each root a harness-relative label.
   Why: A committed path must not contain a home directory.

6. Use `cursor-user` for the Cursor user skills directory.
   Why: The label names the root. The absolute path stays on the machine.

7. Use `cursor-plugin-cache` for the Cursor plugin cache.
   Why: That cache holds own plugins and marketplace plugins.

8. Use `claude-user`, `agents-user`, or `cursor-project` for those roots.
   Why: Each label names one harness root.

9. Do not write a home path, a username, or a host name.
   Why: Those values do not belong in the index.

10. Run `python3 check.py refresh --root <label>=<path>` once per root.
    Why: One command scans every root and writes one user-layer result.

11. Read `missing-root: <label>` on stderr as an absent root.
    Why: A missing directory is a fact. Do not guess its skills.

12. Do not invent rows for a missing root.
    Why: An invented row would describe a skill that is not installed.

13. Leave each installed skill and each installed plugin unchanged.
    Why: A port is a copy. The original stays where the harness installed it.

14. Keep every index row whose source is `reference`.
    Why: The sample rows are the baseline. A refresh must keep them.

15. Index each found skill as `user`, `own-plugin`, or `marketplace`.
    Why: The selection table needs the source of every copy.

16. Treat a publisher named `p10ns11y` or `thecuriousts` as `own-plugin`.
    Why: Those publishers are the owner's plugins.

17. Treat every other publisher in the plugin cache as `marketplace`.
    Why: The rest of the cache is marketplace plugins. When two layouts write the same labeled path or the same selection key, keep one row.

18. Read `plugin.json` at the plugin root when `.cursor-plugin/plugin.json` is absent.
    Why: An Agent Plugins 1.1 package keeps its manifest at the plugin root.

19. Prefer `.cursor-plugin/plugin.json` when both manifest files exist.
    Why: Current cache rows keep the name from the Cursor manifest.

20. Accept a root manifest with or without `$schema`.
    Why: The checker needs the name and the license.

21. Read the license from that same manifest for a marketplace plugin.
    Why: A clear MIT license allows a port. An unclear license blocks the port.

22. Keep skills in `skills/`.
    Why: That is where an Agent Plugins package stores a skill.

23. Print `hooks: <plugin> 1.1.0` when root `hooks.json` uses the Agent Plugins 1.1.0 schema.
    Why: The line is refresh output. It is not a new index column.

24. Use a cache label that ends in `plugin-cache` or `plugins-cache`.
    Why: `cursor-plugin-cache` and `agent-plugins-cache` are both plugin caches.

25. Select a skill whose id contains every word of one work row.
    Why: Fit is a check against `rules/active-work.tsv`, not a guess.

26. Count a word of three letters or more.
    Why: Short words such as "map" are part of a skill id.

27. Ignore a word on the stop list inside the checker.
    Why: Words such as "the" and "for" do not identify a skill.

28. Require a description of at least eight words.
    Why: A short description is not enough instruction to load.

29. Require two ordered steps or one fenced code block.
    Why: A skill with no steps and no example is weak.

30. Reject a skill that matches no work row.
    Why: The reason is `fit`.

31. Reject a skill that fails the quality test.
    Why: The reason is `quality`.

32. Keep one copy when the same skill id fits more than once.
    Why: The harness should load one skill for one intent.

33. Prefer a `user` copy over an `own-plugin` copy.
    Why: The user copy is the one the operator placed.

34. Prefer an `own-plugin` copy over a `marketplace` copy.
    Why: The owner's plugin outranks a marketplace copy of the same id.

35. Prefer the `flowingstack` plugin when the source rank is equal.
    Why: That plugin is the flow stack the operator already runs.

36. Reject each other copy as `duplicate of <winner root>`.
    Why: The winner root is a label, not a home path.

37. Keep the winner when its skill folder has no self-contained script.
    Why: The decision is `keep`. The skill stays a skill.

38. Convert the winner when that folder holds one `.py` or `.sh` file.
    Why: A self-contained script can run without the rest of the plugin.

39. Skip a script larger than 20000 bytes.
    Why: A large script is not a small port.

40. Skip a script that imports a sibling file in its folder.
    Why: A sibling import is not self-contained.

41. Read the license before you copy a marketplace skill.
    Why: A clear license is MIT, Apache, BSD, ISC, Unlicense, or 0BSD.

42. Treat a user skill and an own-plugin skill as licensed to the owner.
    Why: The owner already holds those copies.

43. Record `port blocked: license` when a marketplace license is unclear.
    Why: An unclear license stops the copy. Use that exact reason.

44. Do not copy a skill whose license is unclear.
    Why: No file under `ported/` may exist for a blocked skill.

45. Write a clear port under `user/ported/<skill-id>/`, or under `<user-dir>/ported/<skill-id>/`.
    Why: The port stays in the user layer. The installed skill stays put. The shipped `ported/` tree stays unchanged.

46. Keep the upstream license notice beside the copied script.
    Why: A clear license still requires its notice on the copy.

47. Add a test that runs for that port.
    Why: A port is done only when its test passes.

48. Write every decision in the user-layer `rules/selection.tsv`.
    Why: The table is the record of keep, reject, convert, and blocked. The committed selection table stays as shipped.

49. For every `keep` or `convert` skill, add a `refresh` forest in the user layer when that skill is not already a forest entry.
    Why: The user-layer `rules/entries.tsv` can name a forest only when the user-layer `rules/forests.tsv` already has that entry skill.

50. For every `keep` or `convert` skill, add a `refresh` row in the user-layer `rules/entries.tsv`.
    Why: The intent pattern is the skill id with hyphens turned into spaces. A later route can then match that skill. A shorter pattern such as `harvest` does not collide with a longer pattern such as `cursor transcript harvest`.

51. For every `keep` or `convert` skill, add a `refresh` `next` row to `stop` in the user layer when that skill has no active next row.
    Why: A new forest entry must reach stop.

52. Leave every `hand` row in the user-layer `rules/forests.tsv`, `rules/entries.tsv`, and `rules/next.tsv` unchanged.
    Why: Hand rows are the operator seed. Refresh must not rewrite them. The committed hand rows stay as shipped.

53. Do not add a guard row for every indexed skill.
    Why: The seed guards stay. Hundreds of new guards would hide them.

54. Run the same refresh command again.
    Why: The second result must match the first.

55. Stop when the second result differs from the first.
    Why: A drift means the steps are unstable. A repeated hooks line is not a file change.

56. Run `python3 check.py route --intent <intent> --host <alias>`.
    Why: The checker matches the table and prints the route record. It does not walk skill descriptions.

57. Store the printed JSON object when the command exits 0 or 3.
    Why: Exit 3 means the table missed. The record names the direct harness route.

58. Stop when the command exits 1.
    Why: A stale index is a failed check. Do not run sha256sum and do not guess a skill.

## Done when

- The committed tables under `index/` and `rules/` are byte-identical to the shipped defaults.
- The user-layer `index/skills.tsv` has one row for each skill you found, plus the reference rows.
- Two cache layouts that share a labeled path leave one index row and one selection row.
- The user-layer `rules/selection.tsv` has one decision and a reason for each found skill.
- Each `keep` or `convert` skill has a `refresh` routing row in the user-layer `rules/entries.tsv`, plus a matching forest and a `next` row to `stop` when those rows were missing.
- Every `hand` row is unchanged.
- `git status` stays clean after the refresh.
- A missing root is named and has no invented rows.
- Each convert row has a passing test under the user-layer `ported/<skill-id>/`.
- A blocked row has the reason `port blocked: license` and no port directory.
- A second run with no file change prints `diff empty`. A `hooks: <plugin> 1.1.0` line may follow.
- A root `plugin.json` supplies the name and the license when `.cursor-plugin/plugin.json` is absent.
- `reference/` has the same files as before the run.
- No committed path contains a home directory, a username, or a host name.
