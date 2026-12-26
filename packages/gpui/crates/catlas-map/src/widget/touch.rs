use super::Point;
use std::collections::VecDeque;

const STOP_SPEED: f64 = 10.;

#[derive(Default)]
pub(super) enum Touch {
    #[default]
    Idle,
    Held {
        start: Point,
        last: Point,
        moving: bool,
        samples: VecDeque<(f64, Point)>,
    },
    Sliding {
        velocity: Point,
        time: f64,
    },
}

impl Touch {
    pub(super) fn start(&mut self, p: Point, now: f64) {
        // Catching a fling stops it immediately and must never place a feature.
        *self = Self::Held {
            start: p,
            last: p,
            moving: matches!(self, Self::Sliding { .. }),
            samples: VecDeque::from([(now, p)]),
        };
    }

    pub(super) fn advance(&mut self, p: Point, now: f64) -> Point {
        let Self::Held {
            start,
            last,
            moving,
            samples,
        } = self
        else {
            return Point::default();
        };
        samples.push_back((now, p));
        while samples.len() > 20 || now - samples[0].0 > 100. {
            samples.pop_front();
        }
        *moving |= (p - *start).length() > 8.;
        if !*moving {
            return Point::default();
        }
        p - std::mem::replace(last, p)
    }

    // Returns true for a tap. Release usually repeats the last sample.
    pub(super) fn release(&mut self, now: f64) -> bool {
        let Self::Held {
            moving, samples, ..
        } = std::mem::take(self)
        else {
            return false;
        };
        if !moving {
            return true;
        }
        let (end, b) = samples[samples.len() - 1];
        let (start, a) = samples[0];
        if now - end <= 40. && end > start {
            let v = (b - a) * (1000. / (end - start));
            let speed = v.length();
            // Fade in momentum between precision positioning and a deliberate flick.
            let gain = ((speed - 120.) / (500. - 120.)).clamp(0., 1.);
            let launch_speed = speed.min(8000.) * gain;
            if launch_speed > STOP_SPEED {
                *self = Self::Sliding {
                    velocity: v * (launch_speed / speed),
                    time: now,
                };
            }
        }
        false
    }

    pub(super) fn tick(&mut self, now: f64) -> Point {
        let Self::Sliding { velocity, time } = self else {
            return Point::default();
        };
        // Integrate exponential decay in milliseconds, independent of frame rate.
        let rate = 0.9965_f64.ln();
        let stop = (STOP_SPEED / velocity.length()).ln() / rate;
        let dt = (now - *time).min(stop);
        let decay = (rate * dt).exp();
        let delta = *velocity * ((decay - 1.) / (1000. * rate));
        *velocity = *velocity * decay;
        *time = now;
        if dt >= stop {
            *self = Self::Idle
        }
        delta
    }
}
