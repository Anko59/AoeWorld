use super::Pool;
use std::{sync::mpsc, time::Duration};

#[test]
fn waiting_seats_keep_their_turn_after_a_failed_decision() {
    let pool = Pool::new(1).unwrap();
    let (release, paused) = mpsc::channel();
    let (send, ready) = mpsc::channel();
    pool.spawn_fifo(move || {
        paused.recv().unwrap();
        panic!("one failed decision");
    });
    for session in [27, 8, 41] {
        let reply = send.clone();
        pool.spawn_fifo(move || reply.send(session).unwrap());
    }
    release.send(()).unwrap();
    for session in [27, 8, 41] {
        assert_eq!(ready.recv_timeout(Duration::from_secs(2)), Ok(session));
    }
}
