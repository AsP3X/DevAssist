//! The places a list that narrows as you type can go to, and the rule
//! that narrows it. The terminal app's tool palette and the window's
//! "Go to a tool" both use it.

/// A place a list can go to: its name, and a few words on what it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place<'a> {
    /// What it is called.
    pub name: &'a str,
    /// What it is, in a few words.
    pub about: &'a str,
}

/// The places that `filter` lets through, by their index in `places`:
/// first those whose name holds it, then those whose words alone hold
/// it, each group in the order of `places`. The filter is trimmed, and
/// upper and lower case count as the same. An empty filter lets every
/// place through.
#[must_use]
pub fn matches(filter: &str, places: &[Place<'_>]) -> Vec<usize> {
    let wanted = filter.trim().to_lowercase();
    let has = |text: &str| text.to_lowercase().contains(&wanted);
    let by_name = (0..places.len()).filter(|index| has(places[*index].name));
    let by_about =
        (0..places.len()).filter(|index| !has(places[*index].name) && has(places[*index].about));
    by_name.chain(by_about).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places() -> Vec<Place<'static>> {
        vec![
            Place {
                name: "Home",
                about: "the welcome screen",
            },
            Place {
                name: "Repos",
                about: "local clones of GitHub repositories",
            },
            Place {
                name: "Docker",
                about: "containers, Compose projects, images and volumes",
            },
        ]
    }

    #[test]
    fn names_come_first_then_the_words_each_in_their_order() {
        assert_eq!(matches("o", &places()), [0, 1, 2]);
        assert_eq!(matches("dock", &places()), [2]);
        // "git" is in no name: the words find the place.
        assert_eq!(matches("git", &places()), [1]);
        // "com" is in no name and in two places' words.
        assert_eq!(matches("com", &places()), [0, 2]);
        // A name that holds it comes before words that do.
        assert_eq!(matches("re", &places()), [1, 0]);
        assert_eq!(matches("git1", &places()), [] as [usize; 0]);
    }

    #[test]
    fn the_filter_is_trimmed_and_case_does_not_count() {
        assert_eq!(matches("  DOCK ", &places()), [2]);
        assert_eq!(matches("GitHub", &places()), [1]);
        assert_eq!(matches("", &places()), [0, 1, 2]);
        assert_eq!(matches("   ", &places()), [0, 1, 2]);
        assert_eq!(matches("x", &[]), [] as [usize; 0]);
    }
}
