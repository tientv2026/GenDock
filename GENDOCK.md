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
| Updates from tientv2026/GenDock releases, signed words `GenDock update`, own public key | `update/`, `scripts/sign-update.ps1`, `res/update-key.txt` | `updates_come_from_gendocks_releases_signed_with_its_key` |
| Support button "Support GenDock" opens https://tientv.com/#ung-ho | `update/mod.rs` (`SPONSOR`), `settings/window.rs`, `.github/FUNDING.yml` | `support_goes_to_tientv` |
| Vietnamese corrections ("Trang dự án", "Ủng hộ GenDock") | `i18n/lang/vi.txt` | `vietnamese_keeps_our_corrections` |
| Dock: Store web apps in Edge (Facebook, TikTok) and each Chrome profile get their own button; Chrome's main window stays on its pin | `taskbar/tasks.rs` (`matches_pin`, `pin_for`, `install_suffix`) | `store_web_apps_in_edge_get_their_own_button`, `each_chrome_profile_gets_its_own_button_and_the_main_window_its_pin`, `a_store_web_app_joins_its_own_pin` |
| Lunar calendar: lunar dates, Vietnam's holidays, yearly lunar days as reminders | `calendar/lunar.rs`, hooks in `calendar/panel.rs`, `app.rs` | `the_lunar_calendar_is_wired_in_and_knows_tet` |
| Sets of apps on the dock, opened with one click | `taskbar/sets.rs`, hooks in `pins.rs`, `icons.rs`, `buttons.rs`, `taskbar/mod.rs` | `sets_of_apps_are_hooked_into_the_dock` |
| Prices tab: gold (PNJ), Vietcombank rates, Petrolimex fuel | `market/`, tab `market` | `the_prices_tab_is_a_tab` |
| Chat apps' notifications show sender and message | `notifications/chat.rs`, hooks in `notifications/panel.rs`, `popups/mod.rs` | `chat_apps_show_who_wrote_and_what` |
| Review film in Vietnamese and the README's pictures of GenDock's features: `review_` tests with Vietnamese content, `NP_LANG` for the words | `src/review/`, one `#[path]` line at the end of each tab's `panel.rs` and of `taskbar/bar.rs`, `NP_LANG` in `ui/painter.rs` (`shot::keep`), `scripts/review.py`, `scripts/pictures.py` | `the_review_films_pictures_are_hooked_into_their_tabs` |
| The screenshot key starts after the tile's title (Vietnamese "Ảnh chụp màn hình" ran under it) | `tools/panel.rs` (`key_box`) | `the_screenshot_key_never_runs_under_a_long_title` |
| Pictures write dates and times in their own language (`NP_LOCALE`, tests only), not the PC's | `taskbar/clock.rs` (`locale`), `calendar/dates.rs`, `scripts/pictures.py` | `pictures_write_dates_in_the_language_they_are_drawn_in` |

Adding a GenDock feature or fix: add its row here and its test in
`src/gendock.rs` in the same pull request.

## Merging upstream

1. `git fetch upstream main` (upstream = https://github.com/Rover1218/PixelPerch),
   on a new branch from `main`: `git merge upstream/main`.
2. In conflicts, take upstream's change and put GenDock's back on top of it
   (rename, links, key, support page, the dock rules above). Never take
   upstream's `res/update-key.txt`, `package/gendock.*`, `package/content`,
   icons or LICENSE.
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
