use rinch::prelude::*;

use crate::model::{SetlistId, SongId};

use super::Route;

/// What performance mode has on the stand: a set, or one song on its own.
///
/// The song is the play button beside "Add to setlist" on song detail, which
/// was drawn from the start and did nothing for as long. The cheap way to make
/// it work would have been a setlist of one, made on the tap and deleted on the
/// way out — and a setlist is a row in the database, a card on the Setlists
/// tab, a line in search and an entry in every backup. Anything that ended the
/// app in the middle of the song would have left one behind, named after
/// nothing, in a list somebody keeps by hand. So the song is a thing that can
/// be played in its own right and no setlist is ever involved.
///
/// Carried by [`Route::Performance`] rather than kept only in the store, for
/// the reason the setlist's id always was: what the screen is *for* is the
/// route's business, and it is what `derive::route_orphaned` has to be able to
/// ask about when a record is deleted underneath it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Playing {
    Set(SetlistId),
    Song(SongId),
}

impl Playing {
    /// Whether there is a set around the song on the stand.
    ///
    /// Everything performance mode draws about *position* — the counter, the
    /// chevrons, `up next`, the running order, the strip — is about the set and
    /// not about the song, so a song played on its own draws none of it.
    pub fn is_set(self) -> bool {
        matches!(self, Playing::Set(_))
    }

    /// Where leaving performance mode lands: the screen that is about the
    /// thing that was being played, which is also the one it was started from.
    pub fn home(self) -> Route {
        match self {
            Playing::Set(id) => Route::SetlistDetail(id),
            Playing::Song(id) => Route::SongDetail(id),
        }
    }
}

/// Performance mode: what is playing and, in a set, where in it we are.
#[derive(Clone, Copy)]
pub struct PlaybackStore {
    pub playing: Signal<Option<Playing>>,
    pub index: Signal<usize>,
    /// Whether *this* set is holding the screen on.
    ///
    /// Session state and not a setting, which is the distinction card H1 had to
    /// draw when it built the Settings row beside it. `SettingsStore::keep_awake`
    /// is the answer the user gave once and expects to keep; this is the answer
    /// for the gig currently on, flipped from `1o`'s own bottom bar by somebody
    /// whose set is running long and whose battery is not. Turning it off
    /// mid-song must not silently rewrite the preference, and the preference
    /// changing between sets must not be ignored — so the two are separate
    /// signals and [`start`](Self::start) is the one place they meet.
    pub keep_awake: Signal<bool>,
}

impl PlaybackStore {
    pub fn new() -> Self {
        Self {
            playing: Signal::new(None),
            index: Signal::new(0),
            keep_awake: Signal::new(true),
        }
    }

    /// Begin a set, or one song on its own, with the keep-awake preference the user has actually set.
    ///
    /// The preference arrives as an argument rather than being read from a
    /// `SettingsStore` held on this struct, and that is the point: the compiler
    /// then asks the question at every entry into performance mode, and another
    /// play button added a year from now cannot quietly inherit whatever the
    /// last gig was left on. There are three today — the play glyph on a
    /// setlist card, the button at the foot of setlist detail, and the one on
    /// song detail that plays that song alone — and before H1 the first two left this signal at the `true` it was constructed with, so the
    /// stored preference was written, read back at launch and then never
    /// consulted by anything.
    ///
    /// Nothing is recorded, for a set or for a song: `last_played` is what
    /// somebody says with "Mark as played", and opening a chart on the stand is
    /// not yet having played it.
    pub fn start(self, playing: Playing, keep_awake: bool) {
        self.playing.set(Some(playing));
        self.index.set(0);
        self.keep_awake.set(keep_awake);
    }

    pub fn stop(self) {
        self.playing.set(None);
        self.index.set(0);
    }

    pub fn next(self, len: usize) {
        let i = self.index.get();
        if i + 1 < len {
            self.index.set(i + 1);
        }
    }

    pub fn prev(self) {
        let i = self.index.get();
        if i > 0 {
            self.index.set(i - 1);
        }
    }
}

impl Default for PlaybackStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Settings row is only worth having if starting a set actually asks
    /// it. Before card H1 nothing read `SettingsStore::keep_awake` at all — it
    /// was written, restored on launch, and then this signal sat on the `true`
    /// it was constructed with for the life of the app.
    #[test]
    fn starting_a_set_takes_the_keep_awake_preference_it_is_given() {
        let playback = PlaybackStore::new();
        playback.start(Playing::Set(7), false);
        assert!(!playback.keep_awake.get());

        // And the other way, so the test is not passing on the constructor.
        playback.start(Playing::Set(7), true);
        assert!(playback.keep_awake.get());
    }

    /// Flipping the bar's toggle mid-song changes this set and nothing else;
    /// the next set starts from the preference again. That is the whole reason
    /// the session value and the stored one are two signals.
    #[test]
    fn a_toggle_during_one_set_does_not_survive_into_the_next() {
        let playback = PlaybackStore::new();
        playback.start(Playing::Set(1), true);
        playback.keep_awake.set(false);
        playback.stop();

        playback.start(Playing::Set(2), true);
        assert!(playback.keep_awake.get());
    }

    /// One song starts exactly as a set does: from the top, whatever the last
    /// gig was left at, and with the preference it is handed.
    #[test]
    fn one_song_starts_afresh_after_a_set_left_part_way_through() {
        let playback = PlaybackStore::new();
        playback.start(Playing::Set(1), true);
        playback.next(5);
        playback.next(5);

        playback.start(Playing::Song(7), false);
        assert_eq!(playback.playing.get(), Some(Playing::Song(7)));
        assert_eq!(playback.index.get(), 0);
        assert!(!playback.keep_awake.get());

        // There is nowhere to step to, and stopping leaves nothing on.
        playback.next(1);
        assert_eq!(playback.index.get(), 0);
        playback.stop();
        assert_eq!(playback.playing.get(), None);
    }

    /// A song and a setlist are numbered separately, so song 7 and setlist 7
    /// both exist in an ordinary library and only the variant tells them apart.
    #[test]
    fn leaving_goes_back_to_whichever_screen_it_was_started_from() {
        assert_eq!(Playing::Song(7).home(), Route::SongDetail(7));
        assert_eq!(Playing::Set(7).home(), Route::SetlistDetail(7));
    }
}
