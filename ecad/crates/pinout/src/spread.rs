//! Labels beside each other without touching, each as near to its pin as the others allow.

/// Places that are `room` apart and as near to those wanted as can be, by the sum of the squares. Their order stays.
pub fn spread(wants: &[f32], room: f32) -> Vec<f32> {
    // Less the room before each, the places only may not fall. Groups that would are put in their mean.
    let mut groups: Vec<(f32, usize)> = Vec::new();
    for (i, w) in wants.iter().enumerate() {
        groups.push((w - i as f32 * room, 1));
        while let [.., (a, n), (b, m)] = groups[..]
            && a >= b
        {
            groups.truncate(groups.len() - 2);
            groups.push(((a * n as f32 + b * m as f32) / (n + m) as f32, n + m));
        }
    }
    let flat = groups.iter().flat_map(|(v, n)| std::iter::repeat_n(*v, *n));
    flat.enumerate().map(|(i, v)| v + i as f32 * room).collect()
}

#[cfg(test)]
mod tests {
    use super::spread;

    #[test]
    fn labels_keep_their_distance_and_stay_near() {
        assert_eq!(spread(&[0.0, 10.0, 20.0], 5.0), [0.0, 10.0, 20.0]);
        assert_eq!(spread(&[10.0, 10.0, 10.0], 4.0), [6.0, 10.0, 14.0]);
        let places = spread(&[0.0, 1.0, 2.0, 50.0, 50.5], 3.0);
        assert!(places.windows(2).all(|w| w[1] - w[0] > 2.999), "{places:?}");
        assert!((places[1] - 1.0).abs() < 1e-4 && places[4] < 52.0, "{places:?}");
    }
}
