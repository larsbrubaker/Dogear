//! The voice of a book read aloud, kept in an account and shared by devices.

use dogear_core::model::{EpisodeRef, Kind};
use dogear_core::platform::Fetched;

#[allow(dead_code)]
mod site;
use site::*;

#[test]
fn the_voice_chosen_for_a_book_follows_and_stays() {
    use dogear_core::shelf::{shows, BOOKS};
    let list = r#"{"shows":[{"id":"monte-cristo","kind":"book","title":"It","episodes":[
        {"id":"001","title":"One","media":"read:monte-cristo/001","secs":1100}]}]}"#;
    let book = shows(list, BOOKS, NOW).unwrap().remove(0);
    let (id, chapter) = (book.id.clone(), EpisodeRef::new(&book.id, "001"));
    let site = Site::new();
    let (phone, laptop) = (Device::new(), Device::new());
    phone.state.follow(book);
    phone.open(&site, "ann");
    laptop.at(1).open(&site, "ann");
    for (request, _) in laptop.platform.fetches.take() {
        let list = Fetched::Text(list.into());
        laptop.state.fetched(request, list);
    }
    let voice = |device: &Device| device.state.library().show(&id).unwrap().voice.clone();
    // The laptop holds it, paused, in the first voice.
    laptop.at(2).listen(&chapter, 100.0);
    laptop.settle(&site, "ann");
    phone.at(3).open(&site, "ann");
    phone.state.set_voice(&id, "miles");
    phone.settle(&site, "ann");
    assert_eq!(voice(&phone), "miles");
    laptop.at(4).open(&site, "ann");
    assert_eq!(voice(&laptop), "miles");
    // It has to be loaded again, at the new voice's place.
    laptop.state.toggle();
    let track = laptop.platform.last_track().unwrap();
    assert!(track.media.contains("miles"));
    assert!((track.start - 93.0).abs() < 4.0, "{}", track.start);
    laptop.state.audio_playing();
    // While it plays, a change waits.
    phone.at(5).state.set_voice(&id, "maeve");
    phone.settle(&site, "ann");
    laptop.at(6).open(&site, "ann");
    assert_eq!(voice(&laptop), "miles");
    laptop.state.audio_time(200.0, 1000.0);
    laptop.at(7).state.audio_paused();
    laptop.settle(&site, "ann");
    // Then it is taken, and the later place here is moved to where Maeve says the same words.
    assert_eq!(voice(&laptop), "maeve");
    let moved = laptop.place(&chapter);
    assert!((moved - 200.0 * 0.97 / 0.93).abs() < 0.1, "{moved}");
    // Something else plays on, whatever happens to a book.
    laptop.state.follow(show("pod", Kind::Podcast));
    laptop.state.play(&EpisodeRef::new("pod", "e1"));
    laptop.state.audio_playing();
    laptop.settle(&site, "ann");
    laptop.platform.take_calls();
    phone.at(7).open(&site, "ann");
    phone.state.set_voice(&id, "delia");
    phone.settle(&site, "ann");
    laptop.at(8).open(&site, "ann");
    assert_eq!(voice(&laptop), "delia");
    assert!(laptop.state.is_playing());
    assert_eq!(laptop.platform.take_calls(), Vec::<String>::new());
    laptop.state.audio_paused();
    laptop.settle(&site, "ann");
    // Removed on one, its chapters go from the other.
    phone.at(8).state.unfollow(&id);
    phone.settle(&site, "ann");
    laptop.platform.take_calls();
    laptop.at(9).open(&site, "ann");
    let calls = laptop.platform.take_calls();
    assert!(calls.contains(&"forget monte-cristo".to_string()));
}
