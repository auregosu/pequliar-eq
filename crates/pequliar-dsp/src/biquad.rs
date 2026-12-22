use std::f64::consts::PI;

/// The five numbers that decide what a biquad filter does.
///
/// They are kept apart from the filter's memory ([`Biquad`]) so that the left
/// and right channels can share one set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coefficients {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
}

impl Coefficients {
    /// Leaves the signal unchanged.
    pub const IDENTITY: Self = Self {
        b0: 1.0,
        b1: 0.0,
        b2: 0.0,
        a1: 0.0,
        a2: 0.0,
    };

    /// A bell that boosts or cuts by `gain_db` around `frequency` (in Hz).
    ///
    /// `frequency` must be above zero and below half of `sample_rate`.
    pub fn bell(sample_rate: f64, frequency: f64, gain_db: f64, q: f64) -> Self {
        let big_a = 10f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * frequency / sample_rate;
        let alpha = f64::sin(w0) / (2.0 * q);
        let a0_inverse = big_a / (big_a + alpha);

        let b0 = (big_a * alpha + 1.0) * a0_inverse;
        let b1 = -2.0 * f64::cos(w0) * a0_inverse;
        let b2 = (1.0 - big_a * alpha) * a0_inverse;
        //  a1 = b1
        let a2 = (1.0 - alpha / big_a) * a0_inverse;

        Self {
            b0,
            b1,
            b2,
            a1: b1,
            a2,
        }
    }
}

/// One biquad filter's memory. Each audio channel needs its own.
#[derive(Debug, Clone, Default)]
pub struct Biquad {
    /// Last input
    x1: f64,
    /// Penultimate input
    x2: f64,
    /// Last output
    y1: f64,
    /// Penultimate output
    y2: f64,
}

impl Biquad {
    /// Filters one sample.
    pub fn process(&mut self, coefficients: &Coefficients, input: f64) -> f64 {
        // Calculate next output
        let output =
            coefficients.b0 * input + coefficients.b1 * self.x1 + coefficients.b2 * self.x2
                - coefficients.a1 * self.y1
                - coefficients.a2 * self.y2;
        // Update values of previous samples for future calculations
        self.x2 = self.x1;
        self.x1 = input;
        self.y2 = self.y1;
        self.y1 = output;
        output
    }

    /// Forgets all past audio.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}
