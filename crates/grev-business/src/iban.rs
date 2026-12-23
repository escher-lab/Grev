//! The check digits that show a slip in an IBAN, and in the other numbers that carry them.

/// The two check digits ISO 7064's MOD 97-10 gives a text of digits and capital letters, as an
/// IBAN and a Leitweg-ID carry them. `None` if there is anything else in it.
pub fn check_digits(text: &str) -> Option<u32> {
    let mut rest = 0;
    for character in text.chars().chain("00".chars()) {
        rest = match character {
            '0'..='9' => (rest * 10 + character.to_digit(10)?) % 97,
            // A letter counts as two digits: A is 10 and Z is 35.
            'A'..='Z' => (rest * 100 + character.to_digit(36)?) % 97,
            _ => return None,
        };
    }
    Some(98 - rest)
}

/// Whether an IBAN, written in capitals and without its spaces, can be one: a country's two
/// letters, two check digits, and an account they fit. One digit taken for another always shows,
/// as does one letter for another, and most other slips do.
pub fn iban_is_sound(iban: &str) -> bool {
    // The shortest is Norway's; the standard allows 34.
    if !iban.is_ascii() || !(15..=34).contains(&iban.len()) {
        return false;
    }
    let (country, rest) = iban.split_at(2);
    let (given, account) = rest.split_at(2);
    country.bytes().all(|byte| byte.is_ascii_uppercase())
        && given.bytes().all(|byte| byte.is_ascii_digit())
        && check_digits(&format!("{account}{country}"))
            .is_some_and(|check| given == format!("{check:02}"))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn check_digits_are_those_of_iso_7064() {
        // The example IBAN that banks and the standard's own documents give.
        assert_eq!(check_digits("370400440532013000DE"), Some(89));
        assert_eq!(check_digits("WEST12345698765432GB"), Some(82));
        assert_eq!(check_digits("37 04"), None);
        assert_eq!(check_digits("west"), None);
    }

    #[test]
    fn an_iban_is_sound_when_its_check_digits_fit() {
        for sound in [
            "DE89370400440532013000",
            "GB82WEST12345698765432",
            // One of nothing but noughts, as made-up books have.
            "DE36000000000000000000",
        ] {
            assert!(iban_is_sound(sound), "{sound}");
        }
        for slip in [
            "",
            "DE",
            // A digit wrong, two the wrong way round, and one left out.
            "DE89370400440532013001",
            "DE89370400440532031000",
            "DE8937040044053201300",
            // No check digits, and no country.
            "DEXX370400440532013000",
            "0089370400440532013000",
            // As typed, before it is tidied.
            "de89370400440532013000",
            "DE89 3704 0044 0532 0130 00",
            "DE89370400440532013000DE89370400440532013000",
            "DÉ8937040044053201300",
        ] {
            assert!(!iban_is_sound(slip), "{slip}");
        }
    }

    proptest! {
        #[test]
        fn one_digit_or_letter_taken_for_another_always_shows(
            account in "[0-9A-Z]{11,30}",
            at in 0_usize..34,
            digit in "[0-9]",
            letter in "[A-Z]",
        ) {
            let check = check_digits(&format!("{account}DE")).unwrap();
            let sound = format!("DE{check:02}{account}");
            prop_assert!(iban_is_sound(&sound));
            let at = 4 + at % account.len();
            let other = if sound.as_bytes()[at].is_ascii_digit() {
                digit
            } else {
                letter
            };
            let mut slip = sound.clone();
            slip.replace_range(at..=at, &other);
            prop_assert_eq!(iban_is_sound(&slip), slip == sound);
        }
    }
}
