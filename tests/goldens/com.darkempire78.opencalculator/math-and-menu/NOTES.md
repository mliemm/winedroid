# Open Calculator — math-and-menu journey goldens

- Journey: tests/journeys/com.darkempire78.opencalculator/math-and-menu.auto
  (1 + 2 x 3 / 4 = 2.5, then overflow menu, Support Us dialog, Close).
  Checkpoints: home, result, menu (overflow open), support (dialog),
  closed (back on the calculator).
- `<name>.xml`: winedroid's WINEDROID_UI_DUMP output, frozen as the regression
  golden. validate.sh replays the journey headless and requires an exact
  `diff` match. Regenerate deliberately after an intended projection change.
- menu.xml was regenerated with the math-and-menu journey after the popup
  container bounds fix. The overflow ListView rect was derived from the first
  child's top and the last child's bottom, but the item frames are emitted
  bottom to top, so the golden carried an inverted
  `bounds="[192,200][412,104]"`. The container now spans the minimum top and
  the maximum bottom over every child, so the golden reads
  `bounds="[192,56][412,248]"`, which is the popup frame itself. The projection
  is platform independent and the other four checkpoints are unchanged.
- `windows/result.xml` / `windows/closed.xml`: platform overrides for the
  `result` and `closed` checkpoints. When validate.sh derives
  GOLDEN_PLATFORM=windows from uname it compares against these files instead
  of the shared ones. The only delta in both is the `input` EditText left
  bound, `[316,52][420,137]` in the shared goldens versus `[323,52][420,137]`
  on Windows. The right edge is pinned at 420 by `inputHorizontalScrollView`,
  so the measured width of "2.5" is 104px in the shared goldens and 97px on
  Windows. The Windows width is exactly Arial at 55px with 20px horizontal
  padding: two digit advances of 30.588px plus a period advance of 15.281px
  give 76.458px, ceiled to 77, plus 20 gives 97. The shared 104px implies a
  period advance of 0.42 to 0.44 em against a digit advance of 0.54 em, a
  ratio no common system font has, and no font installed on the Windows host
  reproduces it. The shared width is therefore not explained by font metrics
  alone and needs a regeneration on a macOS host to confirm. home, menu and
  support are shared and match byte for byte on both.
- `<name>.reference.xml`: the same checkpoints on real Android for parity work
  (never machine-compared by the gate).
  Device: Android Emulator "Medium_Phone_API_36.0", Android 16 (API 36),
  arm64-v8a, google_apis_playstore image, 1080x2400. Captured 2026-07-17 with
  scripts/capture_oracle.sh.
- Known divergence at capture time (scripts/diff_ui_dump.py), all real
  winedroid defects to fix, each of which should change a golden deliberately:
    - home/result/closed: `resultDisplay` classed View not TextView; missing
      `history_sliding_layout_button` and clickable `constraintLayout3`; extra
      hidden `history_recylcle_view`; keypad bounds drift ~0.05-0.07 and the
      `input` field projects far too narrow (see basic-math NOTES).
    - menu: overflow items mark the text node clickable=true where real
      Android marks the item's `title` TextView clickable=false (the row is the
      target). Defensible for semantic taps; noted, not yet reconciled.
    - support: the renderer draws the dialog title, but the UI dump omits the
      real Android `alertTitle` TextView node.
