//! Readings of a build's wall stages.
use super::Built;
use std::time::Duration;

impl Built {
    /// The join branch that took longest: the one the join waited for.
    pub fn slowest_join_branch(&self) -> &'static str {
        let [viewers, frame, nearby, ..] = self.phases;
        [("viewers", viewers), ("frame", frame), ("nearby", nearby)]
            .into_iter()
            .max_by_key(|(_, took)| *took)
            .map_or("viewers", |(name, _)| name)
    }

    /// Every timed stage by its phase name.
    pub fn stage_times(&self) -> [(&'static str, Duration); 8] {
        let [viewers, frame, nearby, sessions, observations] = self.phases;
        let [seats, humans, ais] = self.kind_phases;
        [
            ("viewers", viewers),
            ("frame", frame),
            ("nearby", nearby),
            ("session_views", sessions),
            ("observations", observations),
            ("seat_views", seats),
            ("human_frames", humans),
            ("ai_frames", ais),
        ]
    }
}
