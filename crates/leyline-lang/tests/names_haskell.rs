//! What a Haskell name may lose when compared: only its ordinal.

#[test]
fn bare_name_drops_only_the_ordinal() {
    let hs = sorcerer_leyline_lang::by_name("haskell").unwrap();
    assert_eq!(sorcerer_leyline_lang::bare_name(hs, "_f"), "_f");
    assert_eq!(sorcerer_leyline_lang::bare_name(hs, "f#2"), "f");
}
