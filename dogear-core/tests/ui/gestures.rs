use super::*;
use agg_gui::{TouchDeviceId, TouchId};

fn touch(h: &mut Harness, x: f64, y: f64, dx: f64, dy: f64) {
    let (dev, id) = (TouchDeviceId(1), TouchId(1));
    h.app.on_touch_start(dev, id, x, y, None);
    if dx != 0. || dy != 0. {
        h.app.on_touch_move(dev, id, x + dx, y + dy, None);
    }
    h.app.on_touch_end(dev, id);
    h.frame();
}

#[test]
fn reading_page_slides_and_turns_by_touch() {
    for size in [PHONE, SMALL, Size::new(844., 390.), DESKTOP] {
        let mut lib = sample();
        lib.show_mut("holmes").unwrap().source = Source::Shelf {
            list: dogear_core::shelf::BOOKS.into(),
            id: "holmes".into(),
        };
        let mut h = Harness::new(size, lib);
        h.state.read_book(&EpisodeRef::new("holmes", "e1"));
        h.frame();
        h.state.chapter_text(
            1,
            vec![(1..=150)
                .map(|i| format!("Line {i} of the story.\n"))
                .collect()],
        );
        h.frame();
        h.state.turn_page(0.);
        h.frame();
        let mid = size.width / 2.;
        touch(&mut h, size.width - 3., 265., 0., 0.);
        let pos = h.state.position();
        assert!(pos > 0.);
        let before = h.frame();
        h.check("before");
        touch(&mut h, mid, 265., 0., 0.);
        h.platform.now.set(NOW + 110);
        let moving = h.frame();
        assert!(moving != before);
        h.check("sliding");
        h.platform.now.set(NOW + 350);
        let after = h.frame();
        assert!(after != moving && after != before);
        h.check("expanded");
        assert_eq!(pos, h.state.position());
        touch(&mut h, mid, 140., -95., 4.);
        let next = h.state.position();
        assert!(next > pos * 2., "{size:?} {next} {pos}");
        touch(&mut h, mid, 140., 95., 4.);
        assert_eq!(pos, h.state.position());
        touch(&mut h, size.width - 3., size.height - 12., 0., 0.);
        assert_eq!(next, h.state.position());
        touch(&mut h, 3., 20., 0., 0.);
        assert_eq!(pos, h.state.position());
        touch(&mut h, mid, 265., 0., 0.);
        h.platform.now.set(NOW + 590);

        assert!(h.frame() == moving);
        h.platform.now.set(NOW + 700);
        assert!(h.frame() == before);
        touch(&mut h, mid, 265., 65., 75.);
        assert_eq!(pos, h.state.position());
        touch(&mut h, mid, 265., 0., 0.);
        h.platform.now.set(NOW + 810);
        assert!(h.frame() == moving);
        touch(&mut h, mid, 265., 0., 0.);
        h.platform.now.set(NOW + 940);
        assert!(h.frame() == before);
        assert_eq!(pos, h.state.position());
    }
}

pub(super) fn check_highlight(h: &mut Harness) {
    // Sample the empty right margin inside the highlight, away from the words.
    let highlighted = |pixels: Vec<u8>| {
        let pixel = |y: usize| &pixels[(390 * y + 366) * 4..(390 * y + 367) * 4];
        let rows: Vec<_> = (225..680).filter(|&y| pixel(y) != pixel(225)).collect();
        assert!((24..=32).contains(&rows.len()));
        rows[0]
    };
    let top = highlighted(h.frame());
    h.state.narrated_time(401., 2900., Some(1.65));
    assert!(highlighted(h.frame()) > top);
    touch(h, 195., 400., -100., 0.);
    touch(h, 195., 400., 0., 0.);
    h.platform.now.set(NOW + 500);
    assert!(highlighted(h.frame()) > top);
    h.state.narrated_time(400., 2900., Some(1.25));
}
