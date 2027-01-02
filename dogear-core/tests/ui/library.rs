use super::*;

#[test]
fn library_searches_by_author_and_title_and_filters_and_folds() {
    let mut h = Harness::new(PHONE, sample());
    h.state.open_tab(Screen::Library);
    let all = h.frame();
    h.tap(145., 232.);
    assert!(h.frame() != all);
    h.tap(145., 232.);
    h.tap(190., 180.);
    h.tap(90., 285.);
    assert_eq!(h.state.screen(), Screen::Show("holmes".into()));
    h.state.back();
    h.frame();
    h.tap(35., 180.);
    h.tap(90., 109.);
    for word in ["aNN", " lee"] {
        assert!(h.app.on_text_input(word));
        h.frame();
    }
    h.check("library-search");
    h.tap(90., 285.);
    assert_eq!(h.state.screen(), Screen::Show("sea".into()));
}

#[test]
fn phone_keyboard() {
    use agg_gui::{
        input_profile::{set_input_profile, InputProfile},
        widgets::on_screen_keyboard::*,
    };
    struct Voice(Rc<std::cell::Cell<bool>>);
    impl VoiceInput for Voice {
        fn prepare(&mut self) {}
        fn start(&mut self, _: &VoiceContext) {
            self.0.set(true);
        }
        fn stop(&mut self) {}
        fn cancel(&mut self) {}
        fn poll(&mut self) -> VoicePoll {
            VoicePoll {
                state: VoiceState::Ready,
                text: None,
            }
        }
    }
    let mut h = Harness::new(PHONE, sample());
    set_input_profile(InputProfile::MobileAndroid);
    set_enabled(true);
    let started = Rc::new(std::cell::Cell::new(false));
    set_voice_input(Some(Box::new(Voice(started.clone()))));
    h.state.open_tab(Screen::Library);
    h.frame();
    let (dev, id) = (agg_gui::TouchDeviceId(1), agg_gui::TouchId(1));
    h.app.on_touch_start(dev, id, 88., 110., None);
    h.app.on_touch_end(dev, id);
    h.frame();
    std::thread::sleep(std::time::Duration::from_millis(350));
    h.frame();
    h.check("keyboard");
    assert!(is_visible());
    h.tap(358., 511.);
    assert!(started.get(), "top right keyboard key starts dictation");
    set_enabled(false);
    set_voice_input(None);
    set_input_profile(InputProfile::Desktop);
}
