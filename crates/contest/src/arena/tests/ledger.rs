use crate::arena::{
    ledger::{Ledger, Played, Verdict},
    minds::League,
    scene,
};
use serde_json::{Value, json};

/// One run in which `name` has `points` against 50 in every kind, on `land` pieces that agree.
fn value(night: &str, rules: &str, source: &str, points: f64, land: usize) -> Value {
    let won = |points: f64| [points > 50., points < 50.].map(|yes| if yes { land } else { 0 });
    let result = |mind: &str, points: f64| {
        let [better, worse] = won(points);
        json!({"mind": mind, "legs": 6 * land, "land": land, "points": points, "today": 50.,
               "better": better, "worse": worse})
    };
    let kinds: Vec<Value> = scene::all(League::Captains)
        .unwrap()
        .iter()
        .map(|s| json!({"kind": s.kind, "results": [result("Today", 50.), result("new", points)]}))
        .collect();
    json!({
        "stage": "a night", "night": night, "rules": rules, "civilisations": true, "legs": 10,
        "seconds": 1., "kinds": kinds,
        "minds": [{"name": "Today", "idea": "", "source": ""},
                  {"name": "new", "idea": "An idea", "source": source}],
    })
}

fn run(night: &str, rules: &str, source: &str, points: f64, land: usize) -> Played {
    serde_json::from_value(value(night, rules, source, points, land)).unwrap()
}

fn add(ledger: &mut Ledger, played: Played) {
    ledger
        .play(
            played,
            Vec::new(),
            "abc".into(),
            "2027-01-02".into(),
            League::Captains,
        )
        .unwrap();
}

#[test]
fn nights_add_up_until_a_difference_counts() {
    let mut ledger = Ledger::new().unwrap();
    add(&mut ledger, run("a", "r", "s", 60., 6));
    assert_eq!(ledger.land_needed, 10);
    let of = |ledger: &Ledger| {
        let new = ledger.minds.iter().find(|m| m.name == "new").unwrap();
        (
            new.kinds["open"].tally,
            new.kinds["open"].verdict,
            new.better,
        )
    };
    assert_eq!(ledger.leader, "Today");
    assert_eq!(of(&ledger).1, Verdict::Open);
    add(&mut ledger, run("a", "r", "s", 60., 6));
    assert_eq!(of(&ledger).0.land, 6, "the same land again is no news");
    add(&mut ledger, run("b", "r", "s", 80., 6));
    let (tally, verdict, better) = of(&ledger);
    assert_eq!((tally.land, tally.points), (12, 70.));
    assert_eq!(
        (verdict, better),
        (Verdict::Better, ledger.minds[0].kinds.len())
    );
    assert_eq!(ledger.leader, "new");
    assert!(ledger.leads("new", "s") && !ledger.leads("new", "changed"));
    assert!(!ledger.leads("Today", ""));
    // The file as it is stored goes on where it ended.
    let text = serde_json::to_vec(&ledger).unwrap();
    let mut ledger: Ledger = serde_json::from_slice(&text).unwrap();
    add(&mut ledger, run("c", "r", "changed", 60., 6));
    assert_eq!(of(&ledger).0.land, 6, "a changed file starts again");
    assert_eq!(ledger.runs.len(), 4);
    add(&mut ledger, run("d", "other", "changed", 60., 12));
    assert_eq!((ledger.runs.len(), ledger.seasons.len()), (1, 1));
}

#[test]
fn one_kind_that_got_worse_keeps_a_mind_from_leading() {
    let mut ledger = Ledger::new().unwrap();
    let mut played = value("a", "r", "s", 60., 12);
    played["kinds"][3]["results"][1] = json!({"mind": "new", "legs": 72, "land": 12,
        "points": 20., "today": 50., "better": 0, "worse": 12});
    add(&mut ledger, serde_json::from_value(played).unwrap());
    let new = ledger.minds.iter().find(|m| m.name == "new").unwrap();
    assert_eq!((new.worse, new.margin), (1, -30.));
    assert_eq!(ledger.leader, "Today");
}

#[test]
fn a_run_without_civilisations_is_refused() {
    let mut played = value("a", "r", "s", 60., 12);
    played["civilisations"] = json!(false);
    let played = serde_json::from_value(played).unwrap();
    let mut ledger = Ledger::new().unwrap();
    assert!(
        ledger
            .play(
                played,
                Vec::new(),
                String::new(),
                String::new(),
                League::Captains
            )
            .is_err()
    );
}

#[test]
fn each_tournament_keeps_to_its_own_file() {
    let played = || run("a", "r", "s", 60., 12);
    let mut ledger = Ledger::new().unwrap();
    let mut add = |league| ledger.play(played(), Vec::new(), String::new(), String::new(), league);
    add(League::Generals).unwrap();
    assert!(add(League::Captains).is_err());
}
