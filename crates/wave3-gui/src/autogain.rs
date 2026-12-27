//! Finds a good gain while the user talks.

/// 6 seconds of 50 ms readings.
pub const READINGS: usize = 120;
/// Where the loud moments of speech should land.
const GOAL: f32 = -12.0;
/// Quieter than this is the room, not someone talking.
const TALKING: f32 = -50.0;
/// At least a second of talking, or the result means nothing.
const ENOUGH: usize = 20;
/// Close to full scale the real loudness can't be known.
const CLIPPED: f32 = -1.0;

#[derive(Debug, PartialEq)]
pub enum Advice {
    Set(f64),
    /// It was so loud that the right gain can't be worked out in one go.
    SetAndRepeat(f64),
    NotHeard,
}

pub fn advise(gain: f64, readings: &[f32]) -> Advice {
    let mut speech: Vec<f32> = readings.iter().copied().filter(|r| *r > TALKING).collect();
    if speech.len() < ENOUGH {
        return Advice::NotHeard;
    }
    speech.sort_by(f32::total_cmp);
    // One in ten readings is louder. A single cough doesn't count.
    let loud = speech[speech.len() * 9 / 10];
    let tidy = |wanted: f64| ((wanted * 2.0).round() / 2.0).clamp(0.0, 40.0);
    if loud > CLIPPED {
        return Advice::SetAndRepeat(tidy(gain - 12.0));
    }
    Advice::Set(tidy(gain + f64::from(GOAL - loud)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Talking with pauses: mostly room noise and mid levels, some loud moments.
    fn talk(loud: f32) -> Vec<f32> {
        (0..READINGS)
            .map(|i| match i % 6 {
                0 | 1 => -58.0,
                2 | 3 => loud - 10.0,
                _ => loud,
            })
            .collect()
    }

    #[test]
    fn moves_loud_moments_to_the_goal() {
        assert_eq!(advise(20.0, &talk(-24.0)), Advice::Set(32.0));
        assert_eq!(advise(30.0, &talk(-5.0)), Advice::Set(23.0));
        assert_eq!(advise(38.0, &talk(-30.0)), Advice::Set(40.0));
    }

    #[test]
    fn one_cough_changes_nothing_and_silence_is_noticed() {
        let mut coughed = talk(-24.0);
        coughed[2] = -2.0;
        assert_eq!(advise(20.0, &coughed), advise(20.0, &talk(-24.0)));
        assert_eq!(advise(20.0, &[-58.0; READINGS]), Advice::NotHeard);
        assert_eq!(advise(30.0, &talk(-0.1)), Advice::SetAndRepeat(18.0));
    }
}
