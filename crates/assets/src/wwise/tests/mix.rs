use super::*;
use crate::dat::de_civ::{decode_inflated, fixture};
use crate::wwise::{
    catalogue::{Set, build},
    events::Graph,
    names::{EXAMPLE, Names},
};

const PLAY: u32 = 100;
const VOICE: u32 = 200;
const NORTH: u32 = 210;
const SOUTH: u32 = 220;

/// The fields every sound node shares: buses, parent, properties.
fn node(bus: u32, parent: u32, properties: &[(u8, f32)]) -> Vec<u8> {
    let mut out = vec![0; 4];
    out.extend(words(&[bus, parent]));
    out.extend([0, properties.len() as u8]);
    out.extend(properties.iter().map(|p| p.0));
    out.extend(properties.iter().flat_map(|p| p.1.to_le_bytes()));
    out.push(0);
    out
}

fn sound(id: u32, media: u32, parent: u32, decibels: f32) -> (u8, Vec<u8>) {
    let mut out = words(&[id, 0x0001_0001]);
    out.push(0);
    out.extend(words(&[media, 0, 0]));
    out.push(0);
    out.extend(node(0, parent, &[(0, decibels)]));
    (2, out)
}

fn random(id: u32, parent: u32, children: &[u32]) -> (u8, Vec<u8>) {
    let mut out = words(&[id]);
    out.extend(node(0, parent, &[(5, 2.0), (6, 60.0)]));
    out.extend(words(&[children.len() as u32]));
    out.extend(words(children));
    (5, out)
}

fn bus(id: u32, parent: u32, decibels: f32) -> (u8, Vec<u8>) {
    let mut out = words(&[id, parent]);
    if parent == 0 {
        out.extend(words(&[77]));
    }
    out.extend([1, 4]);
    out.extend(decibels.to_le_bytes());
    (8, out)
}

fn objects(all: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let mut out = words(&[all.len() as u32]);
    for (kind, body) in all {
        out.push(*kind);
        out.extend((body.len() as u32).to_le_bytes());
        out.extend(body);
    }
    out
}

fn event(id: u32, action: u32) -> (u8, Vec<u8>) {
    let mut out = words(&[id, 0]);
    out.extend([0, 0, 0, 1]);
    out.extend(words(&[action]));
    (4, out)
}

fn action(id: u32, kind: u8, target: u32) -> (u8, Vec<u8>) {
    let mut out = words(&[id]);
    out.extend([3, kind]);
    out.extend(words(&[target]));
    (3, out)
}

fn speaking() -> Vec<(u8, Vec<u8>)> {
    let mut switch = words(&[VOICE]);
    switch.extend(node(300, 0, &[(0, -1.0)]));
    switch.push(0);
    switch.extend(words(&[number("Realm"), number("Southfolk")]));
    switch.push(0);
    switch.extend(words(&[2, NORTH, SOUTH, 2]));
    switch.extend(words(&[number("Northfolk"), 1, NORTH]));
    switch.extend(words(&[number("Southfolk"), 1, SOUTH]));
    vec![
        event(PLAY, 101),
        action(101, 4, VOICE),
        (6, switch),
        random(NORTH, VOICE, &[211, 212]),
        random(SOUTH, VOICE, &[221]),
        sound(211, 1, NORTH, -3.0),
        sound(212, 2, NORTH, 0.0),
        sound(221, 3, SOUTH, 0.0),
        bus(300, 301, 6.0),
        bus(301, 0, -2.0),
    ]
}

fn graph(all: &[(u8, Vec<u8>)]) -> Graph {
    let mut graph = Graph {
        voice_switch: number("Realm"),
        ..Graph::default()
    };
    graph.add(&objects(all)).unwrap();
    graph.link();
    graph
}

#[test]
fn an_event_speaks_with_the_voice_of_the_civilisation() {
    let graph = graph(&speaking());
    let media = |civ| {
        let all = graph.recordings(PLAY, civ).unwrap();
        all.iter().map(|r| r.media).collect::<Vec<_>>()
    };
    assert!(graph.by_civilisation(PLAY).unwrap());
    assert_eq!(media("northfolk"), [1, 2]);
    assert_eq!(media("Southfolk"), [3]);
    assert_eq!(media("Nobody"), [3], "the default branch answers");
    assert!(graph.recordings(999, "Southfolk").unwrap().is_empty());
}

#[test]
fn volumes_add_up_from_the_sound_to_the_master_bus() {
    let graph = graph(&speaking());
    let first = graph.recordings(PLAY, "Northfolk").unwrap()[0];
    // Sound -3, container +2, switch -1, buses +6 and -2.
    assert!((first.decibels - 2.0).abs() < 1e-5, "{}", first.decibels);
}

#[test]
fn stop_events_play_nothing() {
    let mut all = speaking();
    all[1] = action(101, 1, VOICE);
    assert!(
        graph(&all)
            .recordings(PLAY, "Southfolk")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn containers_that_hold_each_other_end_in_an_error() {
    let all = [
        event(PLAY, 101),
        action(101, 4, 1),
        random(1, 2, &[2]),
        random(2, 1, &[1]),
    ];
    assert!(graph(&all).recordings(PLAY, "").is_err());
}

#[test]
fn truncated_objects_are_refused() {
    let bytes = objects(&speaking());
    for len in 0..bytes.len() {
        assert!(Graph::default().add(&bytes[..len]).is_err());
    }
}

#[test]
fn a_switch_inside_a_container_still_speaks_by_civilisation() {
    let mut all = speaking();
    all[1] = action(101, 4, 400);
    all.push(random(400, 0, &[VOICE]));
    let at = all.iter().position(|o| o.0 == 6).unwrap();
    all[at].1[12..16].copy_from_slice(&400_u32.to_le_bytes());
    let graph = graph(&all);
    assert!(graph.by_civilisation(PLAY).unwrap());
    assert_eq!(graph.recordings(PLAY, "Southfolk").unwrap()[0].media, 3);
}

#[test]
fn units_get_their_sounds_and_an_odd_recording_costs_only_itself() {
    let mut all = speaking();
    all.extend([
        event(103, 104),
        action(104, 4, 500),
        sound(500, 4, 0, -6.0),
        event(105, 106),
        action(106, 4, 510),
        random(510, 0, &[501, 502]),
        sound(501, 5, 510, 0.0),
        sound(502, 99, 510, 0.0), // in no package
    ]);
    let mut effect = sound(600, 4, 0, 0.0);
    effect.1[23] = 1;
    all.push(effect);
    all.push(event(number("Example_Click"), 104));
    let bank = chunk(b"HIRC", &objects(&all));
    let media = [
        (1, pcm(1, 40)),
        (2, pcm(1, 80)),
        (3, pcm(2, 40)),
        (4, pcm(1, 8000)),
        (5, riff(&[9; 18], &[0; 8], &[])),
    ];
    let input = Cursor::new(package(&bank, &media));
    let (mut library, graph) = Library::open([input], "Realm").unwrap();
    let bytes = fixture();
    let dat = decode_inflated(&bytes).unwrap();
    let names: Names = serde_json::from_str(
        r#"{"voice_switch": "Realm",
            "civilisations": {"Northmen": {"game": "North", "bank": "Northfolk"}},
            "units": {"Villager-wood": 1},
            "cues": {"click": "Example_Click", "click-road": {"work": 1}}}"#,
    )
    .unwrap();
    let voices = ["Northmen", "Southfolk"].map(|name| names.voice(name));
    let pack = tempfile::tempdir().unwrap();
    let list = build(&mut library, &graph, &dat, &names, &voices, pack.path()).unwrap();

    let row = list.units["1"];
    assert_eq!(list.units["Villager-wood"], row);
    assert_eq!(list.cues.keys().collect::<Vec<_>>(), ["click"]);
    let [created, selected, attack, moving, hit, die, work] = row;
    assert_eq!((attack, hit, work), (None, None, None));
    assert_eq!(created, moving);
    assert_eq!(selected, die, "the dying graphic names the same event");
    let Set::Spoken(civs) = &list.sets[created.unwrap()] else {
        panic!("a voice for each civilisation");
    };
    assert_eq!((civs["North"].len(), civs["Southfolk"].len()), (2, 1));
    let Set::Shared(clips) = &list.sets[selected.unwrap()] else {
        panic!("one sound for all");
    };
    let (file, gain, seconds) = &list.clips[clips[0]];
    assert!(pack.path().join(file).is_file());
    assert_eq!((*gain, *seconds), (0.501, 1.0));
    assert_eq!(list.skipped.len(), 3, "{:?}", list.skipped);
    assert!(
        build(
            &mut library,
            &graph,
            &dat,
            &names,
            &voices[..1],
            pack.path()
        )
        .is_err()
    );
}

#[test]
fn a_missing_private_file_is_named_with_its_form() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("names.json");
    let error = Names::read(&path).unwrap_err().to_string();
    assert!(error.contains("names.json is missing"), "{error}");
    assert!(error.contains(EXAMPLE) && !error.contains('\n'), "{error}");
    std::fs::write(&path, EXAMPLE).unwrap();
    assert_eq!(Names::read(&path).unwrap().voice("Northmen").game, "North");
}
