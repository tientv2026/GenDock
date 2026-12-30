//! What makes GenDock more than PixelPerch with another name: checks that a
//! merge of PixelPerch (upstream) can't quietly undo. Only tests live here,
//! in a file upstream doesn't have, so a merge can't rewrite them along with
//! what they guard. Each entry of GENDOCK.md's list has its test here; a new
//! GenDock change gets a line there and a test here.

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use crate::taskbar::tasks::{PinKeys, TaskList, TaskWindow, matches_pin};

    fn root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    fn read(rel: &str) -> String {
        std::fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
    }

    /// Every text file under `dir` with one of `exts`.
    fn files(dir: &Path, exts: &[&str], out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                files(&p, exts, out);
            } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| exts.contains(&x)) {
                out.push(p);
            }
        }
    }

    // --- Name and identity ---------------------------------------------------

    #[test]
    fn the_old_name_appears_nowhere_in_the_code_or_its_languages() {
        let mut all = Vec::new();
        files(&root().join("src"), &["rs", "txt"], &mut all);
        let found: Vec<String> = all
            .iter()
            .filter(|p| !p.ends_with("gendock.rs"))
            .filter(|p| std::fs::read_to_string(p).unwrap_or_default().to_lowercase().contains("pixelperch"))
            .map(|p| p.strip_prefix(root()).unwrap().display().to_string())
            .collect();
        assert!(found.is_empty(), "PixelPerch is still named in {found:?}: rename it to GenDock");
    }

    #[test]
    fn the_program_is_gendock_with_its_own_identity() {
        let cargo = read("Cargo.toml");
        assert!(cargo.contains("name = \"gendock\""), "Cargo.toml: package name");
        assert!(cargo.contains("tientv2026/GenDock"), "Cargo.toml: repository");
        assert!(read("src/setup/install.rs").contains("\"gendock.exe\""));
        assert!(read("src/main.rs").contains("GenDock.Personal.SingleInstance"));
        assert!(read("src/autostart.rs").contains("w!(\"GenDock\")"));
        let identity = read("src/setup/identity.rs");
        assert!(identity.contains("\"GenDock.Personal\"") && identity.contains("\"CN=GenDock Dev\""));
        assert!(identity.contains("package/gendock.msix") && identity.contains("package/gendock.cer"));
        let manifest = read("package/content/AppxManifest.xml");
        assert!(manifest.contains("Name=\"GenDock.Personal\"") && manifest.contains("Executable=\"gendock.exe\""));
        assert!(read("res/app.manifest").contains("packageName=\"GenDock.SetupApp\""));
    }

    #[test]
    fn the_logo_is_the_gen_family_mark() {
        assert!(root().join("res/logo.svg").is_file() && root().join("res/gendock.ico").is_file());
        assert!(read("res/app.rc").contains("gendock.ico"));
        assert!(read("build.rs").contains("res/gendock.ico"));
        assert!(!root().join("res/pixelperch.ico").exists(), "upstream's icon came back");
    }

    #[test]
    fn the_licence_keeps_both_copyrights_and_the_readme_credits_pixelperch() {
        let licence = read("LICENSE");
        assert!(licence.contains("Rover1218") && licence.contains("tientv2026"));
        assert!(read("README.md").contains("github.com/Rover1218/PixelPerch"));
    }

    // --- Updates -------------------------------------------------------------

    #[test]
    fn updates_come_from_gendocks_releases_signed_with_its_key() {
        let update = read("src/update/mod.rs");
        assert!(update.contains("https://github.com/tientv2026/GenDock/releases/latest/download/"), "update feed");
        assert!(!update.contains("Rover1218/PixelPerch"), "the feed points upstream again");
        assert!(read("src/update/offer.rs").contains("\"GenDock update\\n"));
        assert!(read("scripts/sign-update.ps1").contains("\"GenDock update`n"));
        // Our public key; upstream's is e3a9d873...
        assert!(read("res/update-key.txt").trim().starts_with("1b41f69020637fc4"), "res/update-key.txt is not GenDock's key");
        // With an `upstream` remote, gh picks PixelPerch's repository unless told.
        assert!(read("scripts/release.ps1").contains("release create \"v$Version\" -R tientv2026/GenDock"), "release.ps1 names no repository");
    }

    // --- Support -------------------------------------------------------------

    #[test]
    fn support_goes_to_tientv() {
        assert!(read("src/update/mod.rs").contains("SPONSOR: &str = \"https://tientv.com/#ung-ho\""));
        assert!(!read("src/update/mod.rs").contains("github.com/sponsors/Rover1218"));
        assert!(read("src/settings/window.rs").contains("tr(\"Support GenDock\")"));
        assert!(read(".github/FUNDING.yml").contains("tientv.com"));
    }

    #[test]
    fn settings_offer_no_youtube_channel_of_upstreams_author() {
        assert!(!read("src/update/mod.rs").contains("youtube.com"), "update/mod.rs links a YouTube channel");
        assert!(!read("src/settings/window.rs").contains("Hit::Channel"), "Settings has a YouTube button");
    }

    #[test]
    fn notifications_set_up_only_with_gendocks_own_packages() {
        // Upstream's Windows 10 and ARM packages are signed for PixelPerch.
        let identity = read("src/setup/identity.rs");
        let packages: Vec<&str> = identity.match_indices("include_bytes!(\"../../package/").map(|(i, _)| &identity[i..i + 50]).collect();
        assert!(!packages.is_empty());
        assert!(packages.iter().all(|p| p.contains("package/gendock")), "{packages:?}");
    }

    #[test]
    fn whats_new_shows_gendocks_own_notes() {
        // Upstream's CHANGELOG.md is PixelPerch's notes, with its download links.
        let log = read("CHANGELOG.md");
        assert!(log.contains("version of GenDock") && log.contains("# 1.2.9 (2026-12-14)"), "CHANGELOG.md is not GenDock's");
        assert!(!log.contains("releases/download"), "CHANGELOG.md links upstream's downloads");
        assert!(!read("scripts/release.ps1").contains("\"PixelPerch $Version\""));
    }

    #[test]
    fn the_one_question_asks_for_a_star_on_gendock_not_upstream() {
        let rating = read("src/rating.rs");
        assert!(rating.contains("\"https://github.com/tientv2026/GenDock\""), "rating.rs: GenDock's page");
        // Upstream's Store product is its author's app.
        assert!(!rating.contains("9P2959VB9726") && !rating.contains("Rover1218"));
        assert!(!read("README.md").contains("9P2959VB9726"), "README links upstream's Store page");
    }

    #[test]
    fn upstreams_sponsors_and_governance_are_left_out() {
        let readme = read("README.md");
        assert!(!readme.contains("github.com/sponsors/Rover1218") && !readme.contains("## Sponsors"));
        assert!(!root().join("GOVERNANCE.md").exists(), "GOVERNANCE.md names upstream's maintainer");
        assert!(!read("CONTRIBUTING.md").contains("GOVERNANCE.md"));
    }

    #[test]
    fn issues_and_reports_go_to_gendock_and_its_own_prs_are_not_refused() {
        let mut all = Vec::new();
        files(&root().join(".github"), &["yml", "md"], &mut all);
        for f in ["CONTRIBUTING.md", "SECURITY.md", "CODE_OF_CONDUCT.md", "ACCESSIBILITY.md"] {
            all.push(root().join(f));
        }
        for p in &all {
            let text = std::fs::read_to_string(p).unwrap_or_default();
            assert!(!text.contains("Rover1218/PixelPerch"), "{} sends people to PixelPerch's repository", p.display());
        }
        // Upstream's check turns away PRs that name an AI co-author, as ours do.
        assert!(!root().join(".github/workflows/pr-check.yml").exists());
    }

    // --- Vietnamese ----------------------------------------------------------

    #[test]
    fn vietnamese_keeps_our_corrections() {
        let vi = read("src/i18n/lang/vi.txt");
        for line in ["Project page\tTrang dự án", "Support GenDock\tỦng hộ GenDock"] {
            assert!(vi.lines().any(|l| l.trim_end_matches('\r') == line), "vi.txt lost {line:?}");
        }
    }

    // --- Dock: apps of their own inside a browser ------------------------------

    fn win(h: isize, exe: &str, id: Option<&str>) -> TaskWindow {
        TaskWindow { hwnd: h, title: String::new(), aumid: id.map(String::from), exe: exe.into() }
    }

    #[test]
    fn store_web_apps_in_edge_get_their_own_button() {
        let edge = "C:\\Edge\\msedge.exe";
        let pin = PinKeys { aumid: Some("MSEdge".into()), exe: Some(edge.into()) };
        assert!(!matches_pin(&win(1, edge, Some("FACEBOOK.FACEBOOK_8xx8rvfyw5nnt!App")), &pin));
        assert!(!matches_pin(&win(2, edge, Some("BytedancePte.Ltd.TikTok_6yccndn6064se!App")), &pin));
        assert!(matches_pin(&win(3, edge, Some("MSEdge")), &pin));
    }

    #[test]
    fn each_chrome_profile_gets_its_own_button_and_the_main_window_its_pin() {
        let chrome = "C:\\Chrome\\chrome.exe";
        let mut t = TaskList::new();
        t.set_pins(vec![PinKeys { aumid: Some("Chrome.4UHTGCWOR3VV7MKULKS7T7ESNE".into()), exe: Some(chrome.into()) }]);
        t.upsert(win(1, chrome, Some("Chrome")));
        t.upsert(win(2, chrome, Some("Chrome.UserData.Profile4")));
        t.upsert(win(3, chrome, Some("Chrome.UserData.Profile5")));
        let g = t.groups();
        assert_eq!(g.len(), 3, "Chrome's profiles share a button again");
        assert_eq!((g[0].pin, g[0].windows.clone()), (Some(0), vec![1]), "Chrome's main window left its pin");
    }

    #[test]
    fn a_store_web_app_joins_its_own_pin() {
        let edge = "C:\\Edge\\msedge.exe";
        let mut t = TaskList::new();
        t.set_pins(vec![
            PinKeys { aumid: Some("MSEdge".into()), exe: Some(edge.into()) },
            PinKeys { aumid: Some("FACEBOOK.FACEBOOK_8xx8rvfyw5nnt!App".into()), exe: None },
        ]);
        t.upsert(win(1, edge, Some("FACEBOOK.FACEBOOK_8xx8rvfyw5nnt!App")));
        assert_eq!(t.groups()[1].windows, vec![1]);
        assert!(t.groups()[0].windows.is_empty());
    }

    // --- GenDock's own features -------------------------------------------------

    #[test]
    fn the_lunar_calendar_is_wired_in_and_knows_tet() {
        use crate::calendar::lunar;
        assert!(read("src/calendar/mod.rs").contains("pub mod lunar;"));
        let panel = read("src/calendar/panel.rs");
        assert!(panel.contains("lunar::") && panel.contains("fn remind_lunar"), "calendar/panel.rs: the lunar hooks");
        assert!(read("src/app.rs").contains("calendar::lunar::set("), "app.rs: lunar settings");
        // Tết 2027 is 6 February.
        let l = lunar::of(lunar::gregorian(2027, 2, 6));
        assert_eq!((l.day, l.month, l.leap), (1, 1, false));
    }

    #[test]
    fn the_prices_tab_is_a_tab() {
        assert!(read("src/main.rs").lines().any(|l| l.trim() == "mod market;"));
        assert!(crate::config::PANELS.contains(&"market"));
        assert!(read("src/app.rs").contains("MarketPanel"), "app.rs: make_panel");
        assert!(read("README.md").contains("PNJ, Vietcombank, Petrolimex"), "README: What goes online");
    }

    #[test]
    fn chat_apps_show_who_wrote_and_what() {
        assert!(read("src/notifications/panel.rs").contains("chat::popup_lines("));
        assert!(read("src/popups/mod.rs").contains("chat::SHOWS_MS"));
        let (who, what) = crate::notifications::chat::popup_lines("Zalo", "", "Lan", "Chiều nay họp nhé", true);
        assert_eq!((who.as_str(), what.as_str()), ("Lan", "Chiều nay họp nhé"));
    }

    // --- This list itself ------------------------------------------------------

    #[test]
    fn the_checklist_and_these_tests_are_still_wired_in() {
        assert!(read("src/main.rs").lines().any(|l| l.trim() == "mod gendock;"));
        assert!(read("GENDOCK.md").contains("src/gendock.rs"));
    }
}
