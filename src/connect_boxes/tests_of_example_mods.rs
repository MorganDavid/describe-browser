//! Whether each of `example-mods/` works when it is added to a config as its `README.md` says,
//! because an agent does exactly that.

use super::{tests::*, tests_of_test_config::*};
use crate::{
    commands_for_agents::check_types_of_config_for_tests, temporary_folder::TemporaryFolder,
};
use gpui::TestAppContext;
use std::{fs, path::Path, process::Command};

const TABS: &str = "panel vertical-tabs";
const SPOTIFY_README: &str = include_str!("../../example-mods/spotify-controls/README.md");

/// Adds `added` before `place` in the file. The README has to say each line of it.
fn add_as_the_readme_says(folder: &TemporaryFolder, file: &str, place: &str, added: &str) {
    for line in added.lines() {
        assert!(SPOTIFY_README.contains(line.trim()), "{line}");
    }
    let text = folder.read(file);
    assert_eq!(text.matches(place).count(), 1, "{place} in {file}");
    folder.write(file, &text.replace(place, &format!("{added}\n{place}")));
}

/// Runs the commands of the README, and makes its changes.
fn add_spotify_controls_to_vertical_tabs() -> TemporaryFolder {
    let folder = TemporaryFolder::new();
    write_config_from_template(&folder, "vertical-tabs");
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("example-mods");
    fs::create_dir_all(folder.path().join("setup/reference")).unwrap();
    let mut copy = Command::new("cp");
    copy.arg("-R")
        .arg(examples)
        .arg(folder.path().join("setup/reference"));
    assert!(copy.status().unwrap().success());
    let (_, after) = SPOTIFY_README.split_once("```sh\n").unwrap();
    let (commands, _) = after.split_once("```").unwrap();
    let mut shell = Command::new("sh");
    shell
        .args(["-ec", &commands.replace("<config>", "vertical-tabs")])
        .current_dir(folder.path().join("setup"));
    assert!(shell.status().unwrap().success());

    add_as_the_readme_says(
        &folder,
        "setup/configs/vertical-tabs/layout.json",
        r#"{ "mod": "search-box", "position": "center", "frameless": true },"#,
        r#"{ "mod": "spotify-up-next-queue", "position": "bottomLeft", "frameless": true }"#,
    );
    let layout = "setup/configs/vertical-tabs/layout.json";
    let text = folder.read(layout);
    let line = r#""bottomLeft", "frameless": true }"#;
    folder.write(layout, &text.replacen(line, &format!("{line},"), 1));

    let main = "setup/configs/vertical-tabs/mods/vertical-tabs/main.js";
    add_as_the_readme_says(
        &folder,
        main,
        "import { AddressField } from",
        "import { SpotifyConnect } from \"./spotify-connect.js\";\n\
         import { SpotifyMiniPlayer } from \"./spotify-mini-player.js\";",
    );
    assert!(SPOTIFY_README.contains("Change `init() {` to `init(_props, cx) {`"));
    let text = folder.read(main);
    assert_eq!(text.matches("  init() {").count(), 1);
    folder.write(main, &text.replace("  init() {", "  init(_props, cx) {"));
    add_as_the_readme_says(
        &folder,
        main,
        "    this.addressField = new AddressField();",
        "this.spotifyConnect = new SpotifyConnect();\n\
         this.spotifyMiniPlayer = new SpotifyMiniPlayer(cx);",
    );
    add_as_the_readme_says(
        &folder,
        main,
        "      .child(this.renderBottomBar(canArrange))",
        ".child(this.spotifyConnect.renderBox())\n\
         .child(this.spotifyMiniPlayer.render(this.width, (cx) => this.spotifyConnect.showOrHideBox(cx)))",
    );
    add_as_the_readme_says(
        &folder,
        main,
        "      .child(div().flex_none().on_mouse_down(\"left\", keepPress).child(renderDownloadsButton()));",
        ".child(this.spotifyConnect.renderButton())",
    );
    folder
}

#[gpui::test]
fn the_spotify_controls_work_when_added_as_their_readme_says(cx: &mut TestAppContext) {
    let (setup, cx) = open_in(add_spotify_controls_to_vertical_tabs(), cx);
    cx.simulate_input("start.example");
    press_keys("enter", cx);
    watch_for(300, cx);
    // The browser itself put the example there for the agent.
    let copy = setup
        .folder
        .read("setup/reference/example-mods/spotify-controls/README.md");
    assert_eq!(copy, SPOTIFY_README);
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
    for running in ["spotify-remote", "spotify-up-next-queue"] {
        let (_, running_now) = text.split_once("Running now:").unwrap();
        assert!(running_now.contains(running), "{text}");
    }

    // The note is left of the downloads. A wrong Client ID opens nothing.
    let tabs = setup.web.open_tabs().len();
    let panel = bounds_of(TABS, cx).size;
    let (width, height) = (f32::from(panel.width), f32::from(panel.height));
    click_in(TABS, width - 52., height - 20., cx);
    watch_for(300, cx);
    let sign_in = height - 75.;
    let client_id = sign_in - 38.;
    click_in(TABS, width / 2., client_id, cx);
    cx.simulate_input("0123456789abcdef0123456789abcdef");
    click_in(TABS, width / 2., sign_in, cx);
    watch_for(300, cx);
    assert_eq!(setup.web.open_tabs().len(), tabs + 1);
    let tab = *setup.web.open_tabs().last().unwrap();
    let opened = format!("{:?}", setup.web.calls(tab));
    assert!(
        opened.contains("https://accounts.spotify.com/authorize?client_id=0123456789abcdef"),
        "{opened}"
    );
    let (text, exit_code) = setup.ask_for_problems(cx);
    assert_eq!(exit_code, 0, "{text}");
}

/// Also what has not run yet, such as a click.
#[gpui::test]
fn the_code_of_the_spotify_controls_has_no_mistakes(cx: &mut TestAppContext) {
    let (setup, _) = open_in(add_spotify_controls_to_vertical_tabs(), cx);
    let mistakes = check_types_of_config_for_tests(&setup.folder.path().join("setup"));
    assert_eq!(mistakes, Vec::<String>::new());
}

/// An agent finds an example only through the index, and learns what it is from its README.
#[test]
fn every_example_has_a_readme_and_is_in_the_index_for_agents() {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR"));
    let index = include_str!("../mod_finder/index_for_agents.md");
    let examples = fs::read_dir(repository.join("example-mods")).unwrap();
    for example in examples.flatten().filter(|example| example.path().is_dir()) {
        let name = example.file_name().into_string().unwrap();
        assert!(example.path().join("README.md").is_file(), "{name}");
        let line = format!("- `reference/example-mods/{name}/`: ");
        assert!(index.contains(&line), "{name}");
    }
    let script = include_str!("../../make-app.sh");
    assert!(script.contains("cp -R example-mods "));
}
