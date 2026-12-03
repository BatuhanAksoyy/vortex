use super::*;

fn invite() -> Invite {
    Invite::from_parts(
        [7; 16],
        std::array::from_fn(|i| u8::try_from(i).unwrap_or(0)),
    )
}

#[test]
fn a_grant_opens_only_with_the_nonce_of_the_claim_it_answers() {
    let invite = invite();
    let granted = Pairing::from_parts([3; 16], [4; 32]);
    let sealed = seal_grant(&invite, &[9; NONCE_BYTES], &granted).unwrap();
    assert_eq!(
        open_grant(&invite, &[9; NONCE_BYTES], &sealed).unwrap(),
        granted
    );
    assert!(
        open_grant(&invite, &[8; NONCE_BYTES], &sealed).is_err(),
        "someone with the invitation's key but not the phone's nonce"
    );
    let other = Invite::from_parts([7; 16], [5; 32]);
    assert!(open_grant(&other, &[9; NONCE_BYTES], &sealed).is_err());
    assert!(open_grant(&invite, &[9; NONCE_BYTES], "AAAA").is_err());
}

/// The web client's test holds the same vector: both ends must agree on the
/// digits, not only on themselves.
#[test]
fn the_comparison_code_has_the_digits_the_phone_expects() {
    assert_eq!(code(&invite(), &[1; NONCE_BYTES]).unwrap(), "858 797");
}

#[test]
fn the_code_follows_the_nonce_and_the_invitation() {
    let invite = invite();
    let a = code(&invite, &[1; NONCE_BYTES]).unwrap();
    assert_eq!(a.len(), 7);
    assert_ne!(a, code(&invite, &[2; NONCE_BYTES]).unwrap());
    assert_ne!(
        a,
        code(&Invite::from_parts([7; 16], [9; 32]), &[1; NONCE_BYTES]).unwrap()
    );
}

#[test]
fn a_name_is_cleaned_cut_and_never_empty() {
    assert_eq!(clean_name("  iPhone\u{7}\n "), "iPhone");
    assert_eq!(clean_name(&"x".repeat(100)).chars().count(), NAME_MAX);
    assert_eq!(clean_name("  \t"), "A phone");
}

#[test]
fn what_a_phone_says_reads_and_the_unknown_does_not() {
    let claim = r#"{"type":"pair_claim","name":"Pixel","nonce":"AAAAAAAAAAAAAAAAAAAAAA"}"#;
    assert!(matches!(
        serde_json::from_str::<Claim>(claim),
        Ok(Claim::PairClaim { .. })
    ));
    assert!(serde_json::from_str::<Claim>(r#"{"type":"something_new"}"#).is_err());
    assert_eq!(
        parse_nonce("AAAAAAAAAAAAAAAAAAAAAA").unwrap(),
        [0; NONCE_BYTES]
    );
    assert!(parse_nonce("AA").is_err());
}

/// A grant sealed once, by this end; the web client's test opens the same
/// text, so the two cannot drift apart unnoticed.
#[test]
fn a_grant_sealed_before_still_opens() {
    let sealed = "c_RTztz7cv7zsknNU3fbrcYxf9Hn2F1DwrjdEBouhC0QeLlcX9lePSWxdHSW4tlYVFKOP82b14lRmXC7sUM9TxWSA2abmTLAkgTjpgqUg9zn4im77ouNvCpd2oId95fs4ucjYslmfvD7e_eddlN9ScQ";
    let opened = open_grant(&invite(), &[1; NONCE_BYTES], sealed).unwrap();
    assert_eq!(opened, Pairing::from_parts([3; 16], [4; 32]));
}
