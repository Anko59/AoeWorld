use super::{Film, Shown};
use std::collections::BTreeMap;

fn film(change: &[(&str, &str)]) -> Result<Film, String> {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("orders.jsonl"), "").unwrap();
    let game = folder.path().display().to_string();
    let mut env = BTreeMap::from([
        ("FILM_GAME", game.as_str()),
        ("FILM_FROM", "10"),
        ("FILM_TO", "20"),
    ]);
    env.extend(change.iter().copied());
    Film::from_env(|name| env.get(name).map(|value| (*value).to_owned())).map_err(|e| e.to_string())
}

#[test]
fn ten_minutes_of_game_fit_the_film() {
    let film = film(&[]).unwrap();
    assert_eq!(
        (film.camera.as_str(), film.seconds, film.speed_percent()),
        ("fights", 60, 1000)
    );
    let board = film.storyboard().to_string();
    super::super::showcase::Storyboard::parse(&board).expect("a storyboard the recorder takes");
    assert!(board.contains("film=1000&camera=fights"));
}

#[test]
fn a_camera_path_or_a_time_that_makes_no_sense_is_refused() {
    assert!(film(&[("FILM_CAMERA", "10,5,5;12.5,40,8")]).is_ok());
    for wrong in [
        ("FILM_CAMERA", "10,5"),
        ("FILM_TO", "10"),
        ("FILM_FROM", "x"),
        ("FILM_GAME", "/none"),
    ] {
        assert!(film(&[wrong]).is_err(), "{wrong:?}");
    }
}

#[test]
fn a_film_says_which_minutes_it_shows() {
    let film = film(&[]).unwrap();
    let mut whole = Shown::default();
    whole.at(5.0, 10.0, true, 60.0);
    whole.at(20.0, 10.0, false, 60.0);
    whole.at(80.0, 20.0, false, 60.0);
    whole.at(95.0, 22.0, false, 60.0); // encoding; the take is over
    assert_eq!(whole.report(&film), "film: shows game minutes 10.0 to 20.0");

    let mut slow = Shown::default();
    slow.at(20.0, 10.0, false, 60.0);
    slow.at(80.0, 12.0, false, 60.0);
    assert!(slow.report(&film).contains("10.0 to 12.0, not to 20"));
    assert!(Shown::default().report(&film).contains("never ran"));
}
