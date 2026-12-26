use catlas_map::Point;
#[path = "../src/widget/touch.rs"]
mod touch;
use touch::Touch;

#[test]
fn pan_follows_both_axes_and_pause_suppresses_fling() {
    let mut t = Touch::Idle;
    t.start(Point::default(), 0.);
    assert_eq!(t.advance(Point::new(3., 4.), 5.), Point::default());
    assert_eq!(t.advance(Point::new(60., 40.), 20.), Point::new(60., 40.));
    assert_eq!(t.advance(Point::new(60., 120.), 35.), Point::new(0., 80.));
    assert!(!t.release(100.));
    assert!(matches!(t, Touch::Idle));
}

fn flick() -> Touch {
    let mut t = Touch::Idle;
    t.start(Point::default(), 0.);
    t.advance(Point::new(20., -10.), 20.);
    assert!(!t.release(22.));
    t
}

#[test]
fn precision_moves_stop_while_fast_flicks_keep_their_momentum() {
    let travel = |speed: f64| {
        let mut t = Touch::Idle;
        t.start(Point::default(), 0.);
        t.advance(Point::new(speed * 0.1, 0.), 100.);
        assert!(!t.release(101.));
        t.tick(5000.).x
    };
    assert_eq!(travel(100.), 0.);
    assert!((8. ..10.).contains(&travel(200.)));
    assert!((280. ..285.).contains(&travel(1000.)));
}

#[test]
fn diagonal_slide_decays_and_stops_independently_of_frame_rate() {
    let mut t = flick();
    let a = t.tick(38.);
    let b = t.tick(54.);
    assert!(a.x > b.x && b.x > 0.);
    assert_eq!(a.x, -2. * a.y);
    assert!((a + b - flick().tick(54.)).length() < 1e-8);
    t.tick(5000.);
    assert!(matches!(t, Touch::Idle));
}

#[test]
fn touching_to_stop_is_not_a_tap() {
    let mut t = flick();
    t.start(Point::default(), 40.);
    assert_eq!(t.tick(50.), Point::default());
    assert!(!t.release(60.));
    t.start(Point::default(), 75.);
    assert!(t.release(85.));
}
