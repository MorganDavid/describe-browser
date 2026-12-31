use super::*;
use crate::{
    fake_web_engine::{FakeIcons, make_icon_file},
    mod_finder::WebsiteThatModMayUse,
    reactivity::when_something_changes,
};
use gpui::TestAppContext;
use std::cell::Cell;

const IMAGE: &str = "https://i.example/covers/1.png";
const RED: [u8; 3] = [255, 0, 0];
const BLUE: [u8; 3] = [0, 0, 255];

struct Setup {
    /// Where the images come from.
    websites: Rc<FakeIcons>,
    /// How often mods were told to draw again.
    changes: Rc<Cell<usize>>,
}

#[derive(Clone, Debug, PartialEq)]
enum Seen {
    /// The colour of its first pixel, and how many pixels it has.
    Image([u8; 3], (i32, i32)),
    OnItsWay,
    Refused(String),
    Failed(String),
}

fn open(cx: &mut TestAppContext) -> Setup {
    let websites = Rc::new(FakeIcons::default());
    let changes = Rc::new(Cell::new(0));
    let (downloader, counted) = (websites.clone(), changes.clone());
    cx.update(|cx| {
        let count = move |key, _: &mut App| {
            assert_eq!(key, Key::ImagesFromWebsites);
            counted.set(counted.get() + 1);
        };
        when_something_changes(count, cx);
        ImagesFromWebsites::start(downloader, cx);
    });
    Setup { websites, changes }
}

impl Setup {
    fn answer(&self, address: &str, answer: Result<Vec<u8>, String>, cx: &mut TestAppContext) {
        self.websites.answer(address, answer);
        cx.run_until_parked();
    }

    fn fail(&self, address: &str, cx: &mut TestAppContext) {
        self.answer(address, Err("the answer was 404".into()), cx);
    }
}

fn allow(hosts: &[&str]) -> WebsitesToShowImagesFrom {
    let websites = hosts.iter().map(|host| WebsiteThatModMayUse {
        host: host.to_string(),
        port: None,
        path: "/".into(),
    });
    websites.collect::<Vec<_>>().into()
}

fn look(address: &str, cx: &mut TestAppContext) -> Seen {
    look_as("albums", &allow(&["i.example"]), address, 16., cx)
}

/// On a sharp screen.
fn look_as(
    mod_id: &str,
    websites: &WebsitesToShowImagesFrom,
    address: &str,
    side: f32,
    cx: &mut TestAppContext,
) -> Seen {
    let space = size(px(side), px(side));
    let found = cx
        .update(|cx| look_up_image_from_website(address, &mod_id.into(), websites, space, 2., cx));
    cx.run_until_parked();
    match found {
        Ok(Some(picture)) => {
            let pixels = picture.as_bytes(0).unwrap();
            let size = picture.size(0);
            Seen::Image(
                [pixels[2], pixels[1], pixels[0]],
                (size.width.0, size.height.0),
            )
        }
        Ok(None) => Seen::OnItsWay,
        Err(WhyThereIsNoImage::IsRefused(problem)) => Seen::Refused(problem),
        Err(WhyThereIsNoImage::Failed(problem)) => Seen::Failed(problem),
    }
}

fn wait(time: Duration, cx: &mut TestAppContext) {
    cx.executor().advance_clock(time);
    cx.run_until_parked();
}

fn number(number: usize) -> String {
    format!("https://i.example/{number}")
}

/// So large that only a few of them fit in the memory. Its pixels can't be made smaller.
fn make_large_file() -> Vec<u8> {
    let mut noise = 1_u32;
    let picture = image::RgbImage::from_fn(1100, 1100, |_, _| {
        noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let [red, green, blue, _] = noise.to_be_bytes();
        image::Rgb([red, green, blue])
    });
    let mut file = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut file, image::ImageFormat::Png)
        .unwrap();
    let file = file.into_inner();
    assert!((3_000_000..MOST_BYTES).contains(&file.len()));
    file
}

#[gpui::test]
fn an_image_is_downloaded_once_and_mods_draw_again(cx: &mut TestAppContext) {
    let setup = open(cx);
    for _ in 0..3 {
        assert_eq!(look(IMAGE, cx), Seen::OnItsWay);
    }
    assert_eq!(setup.changes.get(), 0);
    setup.answer(IMAGE, Ok(make_icon_file(RED)), cx);
    assert_eq!(setup.changes.get(), 1);
    for _ in 0..3 {
        assert_eq!(look(IMAGE, cx), Seen::Image(RED, (32, 32)));
    }
    // The part after # is never sent, so it is the same image.
    assert_eq!(look(&format!("{IMAGE}#a"), cx), Seen::Image(RED, (32, 32)));
    wait(Duration::from_secs(3600), cx);
    assert_eq!(look(IMAGE, cx), Seen::Image(RED, (32, 32)));
    assert_eq!(setup.websites.take_asked(), [IMAGE]);
    assert_eq!(setup.changes.get(), 1);
}

#[gpui::test]
fn only_what_mod_json_names_is_asked_for(cx: &mut TestAppContext) {
    let setup = open(cx);
    let long = format!("https://i.example/{}", "a".repeat(LONGEST_ADDRESS));
    // Each of these letters is nine once it is sent.
    let grows = format!("https://i.example/{}", "\u{20ac}".repeat(300));
    for (address, expected) in [
        (
            "https://other.example/1.png",
            r#"needs "https://other.example/" in "websitesThisModMayShowImagesFrom""#,
        ),
        ("https://a.i.example/1.png", "https://a.i.example/"),
        ("http://i.example/1.png", "starts with https://"),
        ("https://127.0.0.1/1.png", "a number instead"),
        ("data:image/png;base64,AAAA", "starts with https://"),
        ("not an address", "isn't the address"),
        (&long, "longer than 2048"),
        (&grows, "longer than 2048"),
    ] {
        let Seen::Refused(problem) = look(address, cx) else {
            panic!("{address} isn't refused");
        };
        assert!(problem.contains(expected), "{problem}");
        assert!(problem.len() < 600, "{problem}");
    }
    assert!(setup.websites.take_asked().is_empty());
}

#[gpui::test]
fn a_redirect_must_lead_to_a_website_in_the_list(cx: &mut TestAppContext) {
    let setup = open(cx);
    let both = allow(&["i.example", "cdn.example"]);
    let file = || Ok(make_icon_file(RED));
    for (number_of_image, to, expected) in [
        (0, "https://cdn.example/1.png", None),
        (
            1,
            "https://other.example/1.png",
            Some(r#"needs "https://other.example/""#),
        ),
        (2, "https://10.0.0.1/", Some("a number instead")),
        (3, "http://cdn.example/1.png", Some("starts with https://")),
    ] {
        let address = number(number_of_image);
        look_as("albums", &both, &address, 16., cx);
        setup.websites.send_on(&address, to, file());
        cx.run_until_parked();
        match (look_as("albums", &both, &address, 16., cx), expected) {
            (Seen::Image(..), None) => {}
            (Seen::Failed(problem), Some(expected)) => {
                assert!(problem.contains(expected), "{problem}");
            }
            (seen, _) => panic!("{to}: {seen:?}"),
        }
    }
    // Another mod may not go there, so it gets nothing of what the first one has.
    setup.websites.take_asked();
    assert_eq!(
        look_as("other", &allow(&["i.example"]), &number(0), 16., cx),
        Seen::OnItsWay
    );
    assert_eq!(setup.websites.take_asked(), [number(0)]);
    // It tries again as soon as `mod.json` has another list.
    let all = allow(&["i.example", "cdn.example", "other.example"]);
    assert_eq!(look_as("albums", &all, &number(1), 16., cx), Seen::OnItsWay);
    assert_eq!(setup.websites.take_asked(), [number(1)]);
}

#[gpui::test]
fn a_file_that_can_not_be_shown_is_a_failure(cx: &mut TestAppContext) {
    let setup = open(cx);
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"/>"#;
    let mut broken = make_icon_file(RED);
    broken.truncate(50);
    let answers = [
        (Ok(svg.into()), "it is an SVG"),
        (Ok(b"<!doctype html>".to_vec()), "it isn't a PNG"),
        (Ok(broken), "can't be shown"),
        (Ok(vec![0; MOST_BYTES + 1]), "too large"),
        (Err("the answer was 404".into()), "the answer was 404"),
    ];
    for (place, (answer, expected)) in answers.into_iter().enumerate() {
        let address = number(place);
        look(&address, cx);
        setup.answer(&address, answer, cx);
        let Seen::Failed(problem) = look(&address, cx) else {
            panic!("{expected} was shown");
        };
        assert!(problem.contains(expected), "{problem}");
        // Mods draw again just as they would for an image.
        assert_eq!(setup.changes.take(), 1);
    }
}

#[gpui::test]
fn one_that_failed_is_tried_again_only_later(cx: &mut TestAppContext) {
    let setup = open(cx);
    look(IMAGE, cx);
    setup.fail(IMAGE, cx);
    for _ in 0..3 {
        assert!(matches!(look(IMAGE, cx), Seen::Failed(_)));
    }
    assert_eq!(setup.websites.take_asked(), [IMAGE]);
    wait(TRY_AGAIN_AFTER, cx);
    // Not by itself, only when it is drawn.
    assert!(setup.websites.take_asked().is_empty());
    assert_eq!(look(IMAGE, cx), Seen::OnItsWay);
    setup.answer(IMAGE, Ok(make_icon_file(BLUE)), cx);
    assert_eq!(look(IMAGE, cx), Seen::Image(BLUE, (32, 32)));
}

#[gpui::test]
fn a_slow_website_is_given_up(cx: &mut TestAppContext) {
    let setup = open(cx);
    look(IMAGE, cx);
    wait(LONGEST_DOWNLOAD - Duration::from_secs(1), cx);
    assert_eq!(look(IMAGE, cx), Seen::OnItsWay);
    assert_eq!(setup.websites.count_unanswered(), 1);
    wait(Duration::from_secs(1), cx);
    let Seen::Failed(problem) = look(IMAGE, cx) else {
        panic!("it still waits");
    };
    assert!(problem.contains("it took too long"), "{problem}");
    // The download itself stops too.
    assert_eq!(setup.websites.count_unanswered(), 0);
}

#[gpui::test]
fn only_a_few_are_downloaded_at_once(cx: &mut TestAppContext) {
    let setup = open(cx);
    for place in 0..MOST_DOWNLOADS_AT_ONCE + 2 {
        assert_eq!(look(&number(place), cx), Seen::OnItsWay);
    }
    let first: Vec<_> = (0..MOST_DOWNLOADS_AT_ONCE).map(number).collect();
    assert_eq!(setup.websites.take_asked(), first);
    // A failure makes room just like an image.
    setup.answer(&number(3), Ok(make_icon_file(RED)), cx);
    setup.fail(&number(0), cx);
    let next = [MOST_DOWNLOADS_AT_ONCE, MOST_DOWNLOADS_AT_ONCE + 1].map(number);
    assert_eq!(setup.websites.take_asked(), next);
}

#[gpui::test]
fn a_mod_can_not_ask_for_endless_addresses(cx: &mut TestAppContext) {
    let setup = open(cx);
    for place in 0..MOST_DOWNLOADS_OF_ONE_MOD {
        assert_eq!(look(&number(place), cx), Seen::OnItsWay);
        setup.answer(&number(place), Ok(make_icon_file(RED)), cx);
    }
    setup.websites.take_asked();
    setup.changes.take();
    for _ in 0..2 {
        let Seen::Failed(problem) = look("https://i.example/more", cx) else {
            panic!("there is no limit");
        };
        assert!(problem.contains("more than 60 new images"), "{problem}");
    }
    assert!(setup.websites.take_asked().is_empty());
    // What it has stays, and another mod has a limit of its own.
    assert_eq!(look(&number(0), cx), Seen::Image(RED, (32, 32)));
    let websites = allow(&["i.example"]);
    assert_eq!(look_as("other", &websites, IMAGE, 16., cx), Seen::OnItsWay);
    assert_eq!(setup.websites.take_asked(), [IMAGE]);
    // It draws again by itself once it may.
    assert_eq!(setup.changes.get(), 0);
    wait(TIME_OF_LIMIT, cx);
    assert!(setup.changes.get() > 0);
    assert_eq!(look("https://i.example/more", cx), Seen::OnItsWay);
}

#[gpui::test]
fn it_is_sharp_at_each_size(cx: &mut TestAppContext) {
    let setup = open(cx);
    let websites = allow(&["i.example"]);
    let mut look = |side| look_as("albums", &websites, IMAGE, side, cx);
    look(16.);
    setup.websites.answer(IMAGE, Ok(make_icon_file(RED)));
    look(16.);
    assert_eq!(look(16.), Seen::Image(RED, (32, 32)));
    // The one it has is shown until the other is ready.
    assert_eq!(look(8.), Seen::Image(RED, (32, 32)));
    assert_eq!(look(8.), Seen::Image(RED, (16, 16)));
    assert_eq!(look(16.), Seen::Image(RED, (32, 32)));
    // A mod that shows more sizes at once than are kept doesn't make them again and again.
    for _ in 0..3 {
        for side in 1..=MOST_SIZES_OF_ONE_IMAGE + 3 {
            look(side as f32);
        }
    }
    setup.changes.take();
    for side in 1..=MOST_SIZES_OF_ONE_IMAGE + 3 {
        look(side as f32);
    }
    assert_eq!(setup.changes.get(), 0);
    assert_eq!(setup.websites.take_asked(), [IMAGE]);
}

/// The space that it was drawn in stays as wide and high as the mod said.
#[gpui::test]
fn it_is_never_stretched(cx: &mut TestAppContext) {
    let setup = open(cx);
    look(IMAGE, cx);
    let mut file = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(200, 100, image::Rgb(BLUE))
        .write_to(&mut file, image::ImageFormat::Png)
        .unwrap();
    setup.answer(IMAGE, Ok(file.into_inner()), cx);
    assert_eq!(look(IMAGE, cx), Seen::Image(BLUE, (32, 16)));
}

#[gpui::test]
fn those_that_were_not_drawn_for_long_are_forgotten(cx: &mut TestAppContext) {
    let setup = open(cx);
    let file = make_large_file();
    let fit = MOST_MEMORY / file.len();
    for place in 0..fit {
        look(&number(place), cx);
        setup.answer(&number(place), Ok(file.clone()), cx);
        wait(Duration::from_secs(1), cx);
    }
    // The oldest is drawn again, so the next one is the oldest now.
    assert!(matches!(look(&number(0), cx), Seen::Image(..)));
    wait(Duration::from_secs(1), cx);
    look(&number(fit), cx);
    setup.answer(&number(fit), Ok(file), cx);
    setup.websites.take_asked();
    for (place, is_kept) in [(0, true), (fit, true), (2, true), (1, false)] {
        let seen = look(&number(place), cx);
        assert_eq!(matches!(seen, Seen::Image(..)), is_kept, "{place}");
    }
    // One that is still shown isn't downloaded again at once: it would take the place of
    // another one that is shown, and that one of the next, without an end.
    let Seen::Failed(problem) = look(&number(1), cx) else {
        panic!("it was shown");
    };
    assert!(problem.contains("was forgotten"), "{problem}");
    assert!(setup.websites.take_asked().is_empty());
    wait(TRY_AGAIN_AFTER, cx);
    assert_eq!(look(&number(1), cx), Seen::OnItsWay);
    assert_eq!(setup.websites.take_asked(), [number(1)]);
}

#[gpui::test]
fn what_is_told_of_an_address_has_no_key(cx: &mut TestAppContext) {
    let setup = open(cx);
    let address = "https://i.example/cover.png?key=secret";
    look(address, cx);
    setup.fail(address, cx);
    let Seen::Failed(problem) = look(address, cx) else {
        panic!("it was shown");
    };
    assert!(
        problem.contains("https://i.example/cover.png?…"),
        "{problem}"
    );
    assert!(!problem.contains("secret"), "{problem}");
}
