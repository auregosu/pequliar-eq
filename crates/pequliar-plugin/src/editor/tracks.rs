// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What to call the sounds that come from other tracks.

use crate::{choices::Sound, host::Routing};

/// Longer names of tracks are cut off after this many letters.
pub const NAME_LENGTH: usize = 24;

/// What the spectrum menu calls them: the name of the track that `sound` comes from, and the one of the plugin's own
/// track. `all` are the sounds that the user can choose from. `own` is empty if the
/// DAW doesn't tell the name.
pub fn track_names(
    sound: Sound,
    all: &[Sound],
    routing: Option<&Routing>,
    own: &str,
) -> [String; 2] {
    let mut other = sources(sound, routing);
    // Two bands can react to different channels of the same track.
    let is_same = |another: &&Sound| **another != sound && sources(**another, routing) == other;
    if all.iter().find(is_same).is_some() {
        other += &format!(" ({})", channel_numbers(sound, "/"));
    }
    let own = if own.is_empty() { "This track" } else { own };
    [other, own.to_owned()]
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
    format!("{word} {}", channel_numbers(sound, "/"))
}

/// What the input is called in other DAWs than REAPER, which have no numbers for
/// the channels.
fn auxiliary_input(sound: Sound) -> String {
    if sound.is_single() {
        format!("Auxiliary {}", side(sound).to_lowercase())
    } else {
        "Auxiliary".to_owned()
    }
}

/// Which side of an auxiliary input it is.
fn side(sound: Sound) -> &'static str {
    match sound {
        Sound::Channel3 => "Left",
        Sound::Channel4 => "Right",
        Sound::Track | Sound::Channels34 => "Left + right",
    }
}

/// Such as "3", or "3+4" with a plus sign between them.
pub fn channel_numbers(sound: Sound, between: &str) -> String {
    let channels = sound.channels();
    if sound.is_single() {
        channels.start().to_string()
    } else {
        format!("{}{between}{}", channels.start(), channels.end())
    }
}

/// What the menu of a band calls a sound: the channels, and the tracks that send to them.
/// Other DAWs than REAPER have no numbers for the channels.
pub fn name(sound: Sound, routing: Option<&Routing>) -> String {
    let Some(routing) = routing else {
        return side(sound).to_owned();
    };
    let channels = channel_numbers(sound, "+");
    let sources = routing.sources(&sound.channels()).join(", ");
    if sources.is_empty() {
        return channels;
    }
    format!("{channels}  {}", cut(&sources, NAME_LENGTH))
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
    use crate::host::Receive;

    #[test]
    fn tracks_have_their_names() {
        let receive = |channels, name: &str| Receive {
            channels,
            name: name.to_owned(),
        };
        let mut routing = Routing {
            channel_count: 4,
            receives: vec![receive(3..=4, "Kick"), receive(4..=4, "Snare")],
        };
        let name = |sound, all: &[Sound], routing: &Routing| {
            track_names(sound, all, Some(routing), "Bass").join(" + ")
        };
        let (both, left, right) = (Sound::Channels34, Sound::Channel3, Sound::Channel4);
        assert_eq!(name(both, &[both, left], &routing), "Kick, Snare + Bass");
        assert_eq!(name(left, &[both, left], &routing), "Kick + Bass");

        // Without the snare, both sounds are the kick.
        routing.receives.pop();
        assert_eq!(name(both, &[both], &routing), "Kick + Bass");
        assert_eq!(name(both, &[both, left], &routing), "Kick (3/4) + Bass");
        assert_eq!(name(left, &[both, left], &routing), "Kick (3) + Bass");

        // Nothing arrives any more.
        routing.receives.clear();
        assert_eq!(name(both, &[both], &routing), "Channels 3/4 + Bass");

        let elsewhere = |sound, own| track_names(sound, &[both, left, right], None, own);
        assert_eq!(elsewhere(both, "Bass"), ["Auxiliary", "Bass"]);
        assert_eq!(elsewhere(right, ""), ["Auxiliary right", "This track"]);
    }

    #[test]
    fn long_names_are_cut() {
        assert_eq!(cut("Gęśla", 5), "Gęśla");
        assert_eq!(cut("Lead vocals", 5), "Lead…");
        assert_eq!(cut("Gęśle", 3), "Gęś…");
    }
}
