# What GenDock keeps through every PixelPerch merge

GenDock is PixelPerch by Rover1218 (MIT) with the changes below. Upstream
keeps improving, and its newest code is merged in from time to time. A merge
must never quietly undo one of these. Each one has a test in
`src/gendock.rs`, a file upstream doesn't have, so `cargo test` fails when a
merge takes something back.

| What GenDock changed | Where | Test in `src/gendock.rs` |
|---|---|---|
| Name GenDock everywhere: exe `gendock.exe`, install folder, mutex, Run entry, window classes, translations | whole tree | `the_old_name_appears_nowhere_in_the_code_or_its_languages`, `the_program_is_gendock_with_its_own_identity` |
| Own package identity `GenDock.Personal`, `CN=GenDock Dev`, 1.0.3.0 | `package/`, `setup/identity.rs`, `res/app.manifest` | `the_program_is_gendock_with_its_own_identity` |
| Logo: the Gen family mark | `res/logo.svg`, `res/gendock.ico`, package Assets | `the_logo_is_the_gen_family_mark` |
| LICENSE keeps Rover1218's line and adds tientv2026's; README credits PixelPerch | `LICENSE`, `README.md` | `the_licence_keeps_both_copyrights_and_the_readme_credits_pixelperch` |
| Updates from tientv2026/GenDock releases, signed words `GenDock update`, own public key; `release.ps1` publishes to tientv2026/GenDock even with an `upstream` remote | `update/`, `scripts/sign-update.ps1`, `scripts/release.ps1`, `res/update-key.txt` | `updates_come_from_gendocks_releases_signed_with_its_key` |
| Support button "Support GenDock" opens https://tientv.com/#ung-ho | `update/mod.rs` (`SPONSOR`), `settings/window.rs`, `.github/FUNDING.yml` | `support_goes_to_tientv` |
| Settings' Data & about has no YouTube button (upstream's links its author's channel) | `settings/window.rs` (`update_buttons`), `update/mod.rs` | `settings_offer_no_youtube_channel_of_upstreams_author` |
| Identity packages are only GenDock's; upstream's Windows 10 and ARM ones are not taken (GenDock's own are still to be made with `make-package.ps1 -Others`) | `setup/identity.rs` (`ours`), `package/` | `notifications_set_up_only_with_gendocks_own_packages` |
| What's new in Settings shows GenDock's own `CHANGELOG.md` (from 1.2.9 on), never upstream's notes with their download links; `release.ps1` adds each release's notes on top | `CHANGELOG.md`, `settings/notes.rs` (its test asks for 1.2.9 as the oldest), `settings/window.rs` (What's new scrolls on made-up long notes), `scripts/release.ps1` | `whats_new_shows_gendocks_own_notes` |
| The one question after seven days asks for a star on tientv2026/GenDock; the Store's review link is a placeholder until GenDock has its own Store id (upstream's is its author's app) | `rating.rs` (`PAGE`, `STORE_REVIEW`) | `the_one_question_asks_for_a_star_on_gendock_not_upstream` |
| Upstream's Sponsors section, CodeRabbit line and GOVERNANCE.md (they name its maintainer) are left out | `README.md`, `CONTRIBUTING.md` | `upstreams_sponsors_and_governance_are_left_out` |
| Issue templates, CONTRIBUTING, SECURITY and the rest point to tientv2026/GenDock; upstream's PR check (no AI co-authors) is left out | `.github/`, `*.md` in the root | `issues_and_reports_go_to_gendock_and_its_own_prs_are_not_refused` |
| Vietnamese corrections ("Trang dự án", "Ủng hộ GenDock") | `i18n/lang/vi.txt` | `vietnamese_keeps_our_corrections` |
| Dock: Store web apps in Edge (Facebook, TikTok) and each Chrome profile get their own button; Chrome's main window stays on its pin | `taskbar/tasks.rs` (`matches_pin`, `pin_for`, `install_suffix`) | `store_web_apps_in_edge_get_their_own_button`, `each_chrome_profile_gets_its_own_button_and_the_main_window_its_pin`, `a_store_web_app_joins_its_own_pin` |
| Lunar calendar: lunar dates, Vietnam's holidays, yearly lunar days as reminders | `calendar/lunar.rs`, hooks in `calendar/panel.rs`, `app.rs` | `the_lunar_calendar_is_wired_in_and_knows_tet` |
| Prices tab: gold (PNJ), Vietcombank rates, Petrolimex fuel | `market/`, tab `market` | `the_prices_tab_is_a_tab` |
| Chat apps' notifications show sender and message | `notifications/chat.rs`, hooks in `notifications/panel.rs`, `popups/mod.rs` | `chat_apps_show_who_wrote_and_what` |

Adding a GenDock feature or fix: add its row here and its test in
`src/gendock.rs` in the same pull request.

## Merging upstream

1. `git fetch upstream main` (upstream = https://github.com/Rover1218/PixelPerch),
   on a new branch from `main`: `git merge upstream/main`.
2. In conflicts, take upstream's change and put GenDock's back on top of it
   (rename, links, key, support page, the dock rules above). Never take
   upstream's `res/update-key.txt`, `package/gendock.*`, `package/content`,
   icons, LICENSE, `.github/workflows/pr-check.yml`, any `package/pixelperch*`,
   `CHANGELOG.md` or `GOVERNANCE.md`. Upstream keeps some
   files with CRLF endings; keep theirs, or every line conflicts next time.
3. Rename what upstream newly wrote: `git grep -n -i pixelperch -- src` must
   find nothing. Then `$env:NP_WRITE_KEYS=1; cargo test keys_txt` and add the
   renamed keys to every language file.
4. `cargo test --quiet`. Every test in `gendock::tests` must pass, and
   `cargo test gendock` must still list them (if `mod gendock;` went missing
   from `main.rs`, none run).
5. Read upstream's new features for anything that points to Rover1218 (links,
   sponsor pages, feeds, store ids) and send it to GenDock's instead, with a
   row and a test above.
6. Only then build the installer and release.
