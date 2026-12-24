// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! What to call the tracks in the spectrum menu.

use crate::{params::Sound, reaper::Routing};

/// The name of the track that `sound` comes from, and the one of the plugin's own
/// track. `all` are the sounds that the user can choose from.
pub fn track_names(sound: Sound, all: &[Sound], routing: Option<&Routing>) -> [String; 2] {
    let own = routing.and_then(|routing| routing.track_name.clone());
    let mut other = sources(sound, routing);
    // Two bands can react to different channels of the same track.
    let is_same = |another: &&Sound| **another != sound && sources(**another, routing) == other;
    if all.iter().find(is_same).is_some() {
        other += &format!(" ({})", channels(sound));
    }
    [other, own.unwrap_or_else(|| "This track".to_owned())]
}

fn sources(sound: Sound, routing: Option<&Routing>) -> String {
    let Some(routing) = routing else {
        // Only REAPER tells what the other tracks are.
        return auxiliary_input(sound);
    };
    let sources = routing.sources(&sound.channels());
    if !sources.is_empty() {
        return sources.join(", ");
    }
    // Nothing arrives there now.
    let word = if sound.is_single() {
        "Channel"
    } else {
        "Channels"
    };
    format!("{word} {}", channels(sound))
}

/// What the input is called in other DAWs than REAPER.
pub fn auxiliary_input(sound: Sound) -> String {
    let input = sound.auxiliary().map_or(0, |input| input + 1);
    format!("Auxiliary {input}")
}

/// Such as "3" and "3/4", as in REAPER. A plus sign would look as if it belonged to
/// the names.
fn channels(sound: Sound) -> String {
    let channels = sound.channels();
    if sound.is_single() {
        channels.start().to_string()
    } else {
        format!("{}/{}", channels.start(), channels.end())
    }
}

/// Leaves out everything after this many letters.
pub fn cut(name: &str, letters: usize) -> String {
    match name.char_indices().nth(letters) {
        Some((end, _)) => format!("{}…", name[..end].trim_end()),
        None => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reaper::Receive;

    #[test]
    fn tracks_have_their_names() {
        let receive = |channels, name: &str| Receive {
            channels,
            name: name.to_owned(),
        };
        let mut routing = Routing {
            track_name: Some("Bass".to_owned()),
            channel_count: 8,
            receives: vec![receive(3..=4, "Kick"), receive(4..=4, "Snare")],
        };
        let name = |sound, all: &[Sound], routing: &Routing| {
            track_names(sound, all, Some(routing)).join(" + ")
        };
        let (both, left, nothing) = (Sound::Channels34, Sound::Channel3, Sound::Channels56);
        assert_eq!(name(both, &[both, left], &routing), "Kick, Snare + Bass");
        assert_eq!(name(left, &[both, left], &routing), "Kick + Bass");
        assert_eq!(name(nothing, &[nothing], &routing), "Channels 5/6 + Bass");

        // Without the snare, both sounds are the kick.
        routing.receives.pop();
        assert_eq!(name(both, &[both], &routing), "Kick + Bass");
        assert_eq!(name(both, &[both, left], &routing), "Kick (3/4) + Bass");
        assert_eq!(name(left, &[both, left], &routing), "Kick (3) + Bass");

        let elsewhere = track_names(nothing, &[nothing], None);
        assert_eq!(elsewhere, ["Auxiliary 2", "This track"]);
    }

    #[test]
    fn long_names_are_cut() {
        assert_eq!(cut("Gęśla", 5), "Gęśla");
        assert_eq!(cut("Lead vocals", 5), "Lead…");
        assert_eq!(cut("Gęśle", 3), "Gęś…");
    }
}
