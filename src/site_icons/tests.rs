use super::*;
use crate::{
    fake_web_engine::{FakeIcons, make_icon_file},
    reactivity::when_something_changes,
    temporary_folder::TemporaryFolder,
};
use gpui::TestAppContext;
use std::cell::Cell;

const PAGE: &str = "https://a.example/one";
const OTHER_PAGE: &str = "https://a.example/two";
const ICON: &str = "https://a.example/icon.png";
const OTHER_ICON: &str = "https://a.example/other.png";
const RED: [u8; 3] = [255, 0, 0];
const BLUE: [u8; 3] = [0, 0, 255];

struct Setup {
    icons: Rc<FakeIcons>,
    site_icons: Entity<SiteIcons>,
    storage: Storage,
    /// How often something was told to draw again.
    changes: Rc<Cell<usize>>,
    _folder: TemporaryFolder,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Seen {
    Icon([u8; 3]),
    GrayBox,
    Letter,
}

fn open(cx: &mut TestAppContext) -> Setup {
    let folder = TemporaryFolder::new();
    let (storage, _) = Storage::open_without_thread(&folder.path().join("data"));
    open_with(storage, folder, cx)
}

fn open_with(storage: Storage, folder: TemporaryFolder, cx: &mut TestAppContext) -> Setup {
    let icons = Rc::new(FakeIcons::default());
    let events = icons.listen();
    let changes = Rc::new(Cell::new(0));
    let counted = changes.clone();
    let site_icons = cx.update(|cx| {
        let count = move |key, _: &mut App| {
            assert_eq!(key, Key::SiteIcons);
            counted.set(counted.get() + 1);
        };
        when_something_changes(count, cx);
        SiteIcons::start(icons.clone(), events, storage.clone(), cx)
    });
    Setup {
        icons,
        site_icons,
        storage,
        changes,
        _folder: folder,
    }
}

impl Setup {
    fn tell(&self, event: PageIconEvent, cx: &mut TestAppContext) {
        self.icons.tell(event);
        cx.run_until_parked();
    }

    fn load(&self, tab: TabId, url: &str, cx: &mut TestAppContext) {
        let url = url.into();
        self.tell(PageIconEvent::Loads { tab, url }, cx);
    }

    fn name_icon(&self, tab: TabId, url: &str, icon: &str, cx: &mut TestAppContext) {
        self.icons.name_icon(tab, url, icon);
        cx.run_until_parked();
    }

    fn answer(&self, icon: &str, color: [u8; 3], cx: &mut TestAppContext) {
        assert!(self.icons.answer(icon, Ok(make_icon_file(color))));
        cx.run_until_parked();
    }

    fn fail(&self, icon: &str, cx: &mut TestAppContext) {
        assert!(self.icons.answer(icon, Err("no".into())));
        cx.run_until_parked();
    }
}

fn look(url: &str, cx: &mut TestAppContext) -> Seen {
    look_in_mode(false, url, cx)
}

fn look_in_mode(is_dark: bool, url: &str, cx: &mut TestAppContext) -> Seen {
    cx.update(|cx| match look_up_icon(url, is_dark, cx) {
        SiteIconNow::Known(picture) => {
            let pixels = picture.as_bytes(0).unwrap();
            Seen::Icon([pixels[2], pixels[1], pixels[0]])
        }
        SiteIconNow::OnItsWay => Seen::GrayBox,
        SiteIconNow::Missing => Seen::Letter,
    })
}

fn wait(time: Duration, cx: &mut TestAppContext) {
    cx.executor().advance_clock(time);
    cx.run_until_parked();
}

#[gpui::test]
fn a_gray_box_becomes_the_icon(cx: &mut TestAppContext) {
    let setup = open(cx);
    let tab = TabId::new();
    assert_eq!(look(PAGE, cx), Seen::Letter);
    setup.load(tab, PAGE, cx);
    assert_eq!(look(PAGE, cx), Seen::GrayBox);
    assert_eq!(look(OTHER_PAGE, cx), Seen::Letter);
    setup.name_icon(tab, PAGE, ICON, cx);
    // Also once the rest of the page is there, or the tab has gone.
    setup.tell(PageIconEvent::StoppedLoading(tab), cx);
    assert_eq!(look(PAGE, cx), Seen::GrayBox);
    let before = setup.changes.get();
    setup.answer(ICON, RED, cx);
    assert_eq!(look(PAGE, cx), Seen::Icon(RED));
    assert_eq!(setup.changes.get(), before + 1);

    // It stays while the page loads again, and isn't downloaded again.
    setup.load(tab, PAGE, cx);
    assert_eq!(look(PAGE, cx), Seen::Icon(RED));
    setup.name_icon(tab, PAGE, ICON, cx);
    setup.tell(PageIconEvent::Closed(tab), cx);
    assert_eq!(look(PAGE, cx), Seen::Icon(RED));
    assert_eq!(setup.icons.take_asked(), [ICON]);
}

#[gpui::test]
fn drawing_downloads_nothing(cx: &mut TestAppContext) {
    let setup = open(cx);
    for number in 0..500 {
        let url = format!("https://{number}.example/");
        assert_eq!(look(&url, cx), Seen::Letter);
    }
    cx.run_until_parked();
    assert!(setup.icons.take_asked().is_empty());
}

#[gpui::test]
fn it_never_stays_gray(cx: &mut TestAppContext) {
    let setup = open(cx);
    // The page fails or closes.
    for end in [PageIconEvent::StoppedLoading, PageIconEvent::Closed] {
        let tab = TabId::new();
        setup.load(tab, PAGE, cx);
        assert_eq!(look(PAGE, cx), Seen::GrayBox);
        setup.tell(end(tab), cx);
        assert_eq!(look(PAGE, cx), Seen::Letter);
    }
    // The page was sent on to another address.
    let tab = TabId::new();
    setup.load(tab, PAGE, cx);
    setup.load(tab, OTHER_PAGE, cx);
    assert_eq!(look(PAGE, cx), Seen::Letter);
    assert_eq!(look(OTHER_PAGE, cx), Seen::GrayBox);

    // The website doesn't answer.
    setup.name_icon(tab, OTHER_PAGE, ICON, cx);
    wait(Duration::from_secs(14), cx);
    assert_eq!(look(OTHER_PAGE, cx), Seen::GrayBox);
    wait(Duration::from_secs(1), cx);
    assert_eq!(look(OTHER_PAGE, cx), Seen::Letter);
    assert!(!setup.icons.answer(ICON, Ok(make_icon_file(RED))));
}

#[gpui::test]
fn a_page_that_names_no_icon_gets_the_usual_one(cx: &mut TestAppContext) {
    let setup = open(cx);
    let name_nothing = |url: &str, cx: &mut TestAppContext| {
        let (tab, url) = (TabId::new(), url.to_string());
        setup.load(tab, &url, cx);
        let names_nothing = PageIconEvent::NamesIcons {
            tab,
            url,
            is_dark: false,
            links: Vec::new(),
        };
        setup.tell(names_nothing, cx);
    };
    name_nothing(PAGE, cx);
    let usual = "https://a.example/favicon.ico";
    assert_eq!(setup.icons.take_asked(), [usual]);
    setup.answer(usual, RED, cx);
    assert_eq!(look(PAGE, cx), Seen::Icon(RED));
    for without in ["data:text/html,hello", "http://a.example/"] {
        name_nothing(without, cx);
        assert_eq!(look(without, cx), Seen::Letter);
    }
    assert!(setup.icons.take_asked().is_empty());
}

#[gpui::test]
fn what_is_not_a_picture_gives_the_letter(cx: &mut TestAppContext) {
    let setup = open(cx);
    let files = [
        b"<!doctype html>Not found".to_vec(),
        make_icon_file(RED)[..60].to_vec(),
        vec![0; MOST_BYTES + 1],
    ];
    for (number, file) in files.into_iter().enumerate() {
        let (page, icon) = (format!("{PAGE}{number}"), format!("{ICON}?{number}"));
        setup.name_icon_in_new_tab(&page, &icon, cx);
        assert!(setup.icons.answer(&icon, Ok(file)));
        cx.run_until_parked();
        assert_eq!(look(&page, cx), Seen::Letter, "{number}");
    }
}

impl Setup {
    fn name_icon_in_new_tab(&self, page: &str, icon: &str, cx: &mut TestAppContext) -> TabId {
        let tab = TabId::new();
        self.load(tab, page, cx);
        self.name_icon(tab, page, icon, cx);
        tab
    }
}

#[gpui::test]
fn a_broken_icon_is_not_asked_for_all_the_time(cx: &mut TestAppContext) {
    let setup = open(cx);
    setup.name_icon_in_new_tab(PAGE, ICON, cx);
    setup.fail(ICON, cx);
    setup.name_icon_in_new_tab(PAGE, ICON, cx);
    assert_eq!(look(PAGE, cx), Seen::Letter);
    assert_eq!(setup.icons.take_asked(), [ICON]);
    wait(TRY_AGAIN_AFTER, cx);
    setup.name_icon_in_new_tab(PAGE, ICON, cx);
    assert_eq!(setup.icons.take_asked(), [ICON]);
}

#[gpui::test]
fn ten_pages_download_an_icon_once(cx: &mut TestAppContext) {
    let setup = open(cx);
    let pages: Vec<_> = (0..10).map(|number| format!("{PAGE}?{number}")).collect();
    for page in &pages {
        setup.name_icon_in_new_tab(page, ICON, cx);
    }
    assert_eq!(setup.icons.take_asked(), [ICON]);
    setup.answer(ICON, RED, cx);
    for page in &pages {
        assert_eq!(look(page, cx), Seen::Icon(RED));
    }
}

#[gpui::test]
fn two_pages_of_one_website_have_their_own(cx: &mut TestAppContext) {
    let setup = open(cx);
    setup.name_icon_in_new_tab(PAGE, ICON, cx);
    setup.name_icon_in_new_tab(OTHER_PAGE, OTHER_ICON, cx);
    setup.answer(OTHER_ICON, BLUE, cx);
    assert_eq!(look(PAGE, cx), Seen::GrayBox);
    setup.answer(ICON, RED, cx);
    assert_eq!(look(PAGE, cx), Seen::Icon(RED));
    assert_eq!(look(OTHER_PAGE, cx), Seen::Icon(BLUE));
}

#[gpui::test]
fn an_address_that_changes_without_loading_keeps_its_icon(cx: &mut TestAppContext) {
    let setup = open(cx);
    let tab = setup.name_icon_in_new_tab(PAGE, ICON, cx);
    let moved = |url: &str| PageIconEvent::Moved {
        tab,
        url: url.into(),
    };
    // Also if it is still being downloaded.
    setup.tell(moved(OTHER_PAGE), cx);
    assert_eq!(look(OTHER_PAGE, cx), Seen::GrayBox);
    setup.answer(ICON, RED, cx);
    let third_page = "https://a.example/three";
    setup.tell(moved(third_page), cx);
    for page in [PAGE, OTHER_PAGE, third_page] {
        assert_eq!(look(page, cx), Seen::Icon(RED));
    }
    // It may have one of its own after all.
    wait(TIME_BETWEEN_CHANGES, cx);
    setup.name_icon(tab, third_page, OTHER_ICON, cx);
    assert_eq!(look(third_page, cx), Seen::Icon(RED));
    setup.answer(OTHER_ICON, BLUE, cx);
    assert_eq!(look(third_page, cx), Seen::Icon(BLUE));
    assert_eq!(look(PAGE, cx), Seen::Icon(RED));
}

#[gpui::test]
fn a_page_can_have_another_icon_in_dark_mode(cx: &mut TestAppContext) {
    let setup = open(cx);
    let tab = setup.name_icon_in_new_tab(PAGE, ICON, cx);
    setup.answer(ICON, RED, cx);
    // Until the page says otherwise, it has the one it had.
    assert_eq!(look_in_mode(true, PAGE, cx), Seen::Icon(RED));
    wait(TIME_BETWEEN_CHANGES, cx);
    setup.icons.name_icon_in_mode(true, tab, PAGE, OTHER_ICON);
    cx.run_until_parked();
    assert_eq!(look_in_mode(true, PAGE, cx), Seen::Icon(RED));
    setup.answer(OTHER_ICON, BLUE, cx);
    let url = OTHER_PAGE.into();
    setup.tell(PageIconEvent::Moved { tab, url }, cx);
    assert_eq!(setup.icons.take_asked(), [ICON, OTHER_ICON]);
    wait(TIME_BEFORE_SAVING, cx);

    // Both are kept, so going back and forth needs no page and no download.
    let mut cx = cx.new_app();
    let setup = open_with(setup.storage, setup._folder, &mut cx);
    for page in [PAGE, OTHER_PAGE] {
        for (is_dark, color) in [(false, RED), (true, BLUE), (false, RED)] {
            assert_eq!(look_in_mode(is_dark, page, &mut cx), Seen::Icon(color));
        }
    }
    assert!(setup.icons.take_asked().is_empty());
}

#[gpui::test]
fn an_icon_in_the_page_changes_at_most_once_a_second(cx: &mut TestAppContext) {
    let setup = open(cx);
    let icon = |[red, green, blue]: [u8; 3]| {
        format!(
            "data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 9 9'>\
             <rect width='9' height='9' fill='rgb({red},{green},{blue})'/></svg>"
        )
    };
    let tab = setup.name_icon_in_new_tab(PAGE, &icon(RED), cx);
    assert_eq!(look(PAGE, cx), Seen::Icon(RED));
    for number in 1..=50 {
        setup.name_icon(tab, PAGE, &icon([0, number, 0]), cx);
        wait(Duration::from_millis(10), cx);
    }
    assert_eq!(look(PAGE, cx), Seen::Icon(RED));
    wait(Duration::from_millis(500), cx);
    // Only the last one.
    assert_eq!(look(PAGE, cx), Seen::Icon([0, 50, 0]));
    assert!(setup.icons.take_asked().is_empty());
    // Those that no page uses are forgotten.
    wait(TIME_BEFORE_SAVING * 2, cx);
    let count = |icons: &SiteIcons, _: &App| icons.icons.len();
    assert_eq!(cx.read_entity(&setup.site_icons, count), 1);
}

#[gpui::test]
fn everything_is_there_after_a_restart(cx: &mut TestAppContext) {
    let setup = open(cx);
    setup.name_icon_in_new_tab(PAGE, ICON, cx);
    setup.answer(ICON, RED, cx);
    setup.name_icon_in_new_tab(OTHER_PAGE, OTHER_ICON, cx);
    setup.fail(OTHER_ICON, cx);
    wait(TIME_BEFORE_SAVING, cx);
    // Neither of the addresses is in the file.
    let file = std::fs::read(setup._folder.path().join("data/core.db")).unwrap();
    assert!(!String::from_utf8_lossy(&file).contains("a.example"));

    let mut cx = cx.new_app();
    let setup = open_with(setup.storage, setup._folder, &mut cx);
    assert_eq!(look(PAGE, &mut cx), Seen::Icon(RED));
    assert_eq!(look(OTHER_PAGE, &mut cx), Seen::Letter);
    assert!(setup.icons.take_asked().is_empty());
}

#[gpui::test]
fn a_failed_save_is_tried_again(cx: &mut TestAppContext) {
    let setup = open(cx);
    setup.storage.fail_every_change(true);
    setup.name_icon_in_new_tab(PAGE, ICON, cx);
    setup.answer(ICON, RED, cx);
    wait(TIME_BEFORE_SAVING, cx);
    setup.storage.fail_every_change(false);
    assert!(setup.storage.load_site_icons().unwrap().1.is_empty());
    let save = |icons: &mut SiteIcons, cx: &mut Context<SiteIcons>| icons.save_before_quitting(cx);
    cx.update_entity(&setup.site_icons, save);
    let (pages, icons) = setup.storage.load_site_icons().unwrap();
    assert_eq!((pages.len(), icons.len()), (1, 1));
}

#[gpui::test]
fn an_old_icon_is_downloaded_again_when_you_visit_its_page(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    let (storage, _) = Storage::open_without_thread(&folder.path().join("data"));
    let save = |icon: &str, age: Duration| SavedIcon {
        id: IconId::of(icon).0,
        png: make_icon_file(RED),
        downloaded_at: now() - milliseconds(age),
    };
    let use_icon = |page: &str, icon: &str| SavedPageWithIcon {
        page: PageId::of(page).in_mode(false).0,
        icon: IconId::of(icon).0,
        last_used_at: 0,
    };
    let hour = Duration::from_secs(60 * 60);
    let icons = vec![
        save(ICON, DOWNLOAD_AGAIN_AFTER + hour),
        save(OTHER_ICON, DOWNLOAD_AGAIN_AFTER - hour),
    ];
    let pages = vec![use_icon(PAGE, ICON), use_icon(OTHER_PAGE, OTHER_ICON)];
    drop(storage.save_site_icons(pages, icons));
    let setup = open_with(storage, folder, cx);

    for (page, icon) in [(PAGE, ICON), (OTHER_PAGE, OTHER_ICON)] {
        assert_eq!(look(page, cx), Seen::Icon(RED));
        assert!(setup.icons.take_asked().is_empty());
        setup.name_icon_in_new_tab(page, icon, cx);
        // The old one stays meanwhile.
        assert_eq!(look(page, cx), Seen::Icon(RED));
        let expected = if icon == ICON { vec![ICON] } else { vec![] };
        assert_eq!(setup.icons.take_asked(), expected);
    }
    setup.answer(ICON, BLUE, cx);
    assert_eq!(look(PAGE, cx), Seen::Icon(BLUE));
}

#[gpui::test]
fn only_the_pages_that_were_used_last_are_kept(cx: &mut TestAppContext) {
    let folder = TemporaryFolder::new();
    let (storage, _) = Storage::open_without_thread(&folder.path().join("data"));
    let address = |number: usize| format!("https://{number}.example/");
    let icon = |number: usize| SavedIcon {
        id: IconId::of(&address(number)).0,
        png: make_icon_file(RED),
        downloaded_at: now(),
    };
    let page = |number: usize| SavedPageWithIcon {
        page: PageId::of(&address(number)).in_mode(false).0,
        icon: IconId::of(&address(number)).0,
        // Several at the same time.
        last_used_at: number as i64 / 10,
    };
    let pages = (0..MOST_PAGES).map(page).collect();
    drop(storage.save_site_icons(pages, (0..MOST_PAGES).map(icon).collect()));
    let setup = open_with(storage, folder, cx);
    // Drawing the oldest one counts as using it.
    assert_eq!(look(&address(0), cx), Seen::Icon(RED));
    setup.name_icon_in_new_tab(PAGE, ICON, cx);
    setup.answer(ICON, BLUE, cx);
    wait(TIME_BEFORE_SAVING, cx);

    let (pages, icons) = setup.storage.load_site_icons().unwrap();
    assert_eq!((pages.len(), icons.len()), (MOST_PAGES, MOST_PAGES));
    assert_eq!(look(&address(0), cx), Seen::Icon(RED));
    assert_eq!(look(PAGE, cx), Seen::Icon(BLUE));
    let is_gone = |number: &usize| look(&address(*number), cx) == Seen::Letter;
    assert_eq!((1..20).filter(is_gone).count(), 1);
}
