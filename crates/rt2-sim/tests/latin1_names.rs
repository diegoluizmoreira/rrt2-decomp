//! Names typed in the editor are stored as Latin-1, one byte per char, like the original writes
//! them; the clone's readers (editor and `rt2-formats`) decode them back unchanged. Before, the
//! editor wrote UTF-8 and the game showed "MauÃ¡" for "Mauá".

use rt2_sim::editor::{self, place, territory};

#[test]
fn place_names_are_latin1_bytes() {
    let mut d = vec![0u8; 0xb4];
    editor::set_place_name(&mut d, "Petrópolis");
    assert_eq!(&d[place::NAME..place::NAME + 11], b"Petr\xf3polis\0");
    assert_eq!(editor::place_name(&d), "Petrópolis");
}

#[test]
fn territory_names_are_latin1_bytes() {
    let mut d = vec![0u8; 0x314];
    editor::set_territory_name(&mut d, "Província do Rio");
    assert_eq!(&d[territory::NAME..territory::NAME + 6], b"Prov\xedn");
    assert_eq!(editor::territory_name(&d), "Província do Rio");
}

#[test]
fn a_name_from_an_original_file_reads_with_its_accent() {
    // Latin-1 bytes as the original game stores them ("Zürich").
    let mut d = vec![0u8; 0xb4];
    d[place::NAME..place::NAME + 6].copy_from_slice(b"Z\xfcrich");
    assert_eq!(editor::place_name(&d), "Zürich");
}

#[test]
fn rule_messages_are_latin1_bytes() {
    let mut r = rt2_sim::scenario::rule::Rule::from_condition("GameYear>=1854", 3).unwrap();
    r.message = "Inauguração em Mauá".into();
    let f = r.to_file();
    assert!(
        f.raw_blobs
            .iter()
            .any(|b| b.starts_with(b"Inaugura\xe7\xe3o em Mau\xe1\0"))
    );
}
