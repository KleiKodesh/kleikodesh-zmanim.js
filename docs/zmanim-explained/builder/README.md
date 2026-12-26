# Zmanim explanation document (for a rav)

- `../index.html`: the page. Never edit it by hand, it is generated.
- Edit `build.js` (text and tables), `full3.js` (the 120 definitions and sources), `notes.py` (quoted sources; run it to refresh `notes.json`; needs SEFORIM_DB and LIBRARY_DB set to the two text databases).
- Rebuild: `node build.js` in this folder (first time on a new PC: `npm install`). It writes `short.docx` here and the page above; an open page reloads itself.
- Check: `python ver14.py` (set PYTHONIOENCODING=utf8).

## Status
- Foundation rows 1 and 2 (place of the sun, midday), and the definition of row 3: wording approved.
- Rows 3-8: rewritten 2026-12-26 in the style of rows 1 and 2, waiting for review. Row 5 (sunrise by city height) has no Torah source.
- 2026-12-27: every remaining step, correction and modelling choice in the code was added (user: leave nothing out), also at the end of row 1.
- A shorter midday calculation was offered, undecided.
- Then: the final landscape Word file, and applying the rav's answers.
