use super::*;
use crate::wwise::events::Graph;

const PLAY: u32 = 100;
const VOICE: u32 = 200;
const BRITONS: u32 = 210;
const OTHERS: u32 = 220;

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
    switch.extend(words(&[number("Civilization"), number("Franks")]));
    switch.push(0);
    switch.extend(words(&[2, BRITONS, OTHERS, 2]));
    switch.extend(words(&[number("Britons"), 1, BRITONS]));
    switch.extend(words(&[number("Franks"), 1, OTHERS]));
    vec![
        event(PLAY, 101),
        action(101, 4, VOICE),
        (6, switch),
        random(BRITONS, VOICE, &[211, 212]),
        random(OTHERS, VOICE, &[221]),
        sound(211, 1, BRITONS, -3.0),
        sound(212, 2, BRITONS, 0.0),
        sound(221, 3, OTHERS, 0.0),
        bus(300, 301, 6.0),
        bus(301, 0, -2.0),
    ]
}

fn graph(all: &[(u8, Vec<u8>)]) -> Graph {
    let mut graph = Graph::default();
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
    assert_eq!(media("britons"), [1, 2]);
    assert_eq!(media("Franks"), [3]);
    assert_eq!(media("Nobody"), [3], "the default branch answers");
    assert!(graph.recordings(999, "Franks").unwrap().is_empty());
}

#[test]
fn volumes_add_up_from_the_sound_to_the_master_bus() {
    let graph = graph(&speaking());
    let first = graph.recordings(PLAY, "Britons").unwrap()[0];
    // Sound -3, container +2, switch -1, buses +6 and -2.
    assert!((first.decibels - 2.0).abs() < 1e-5, "{}", first.decibels);
}

#[test]
fn stop_events_play_nothing() {
    let mut all = speaking();
    all[1] = action(101, 1, VOICE);
    assert!(graph(&all).recordings(PLAY, "Franks").unwrap().is_empty());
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
