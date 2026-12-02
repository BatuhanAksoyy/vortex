use super::*;

fn piece(upload: &str, part: u32, parts: u32, data: &[u8]) -> Piece {
    Piece {
        session: "c1".into(),
        upload: upload.into(),
        name: "notes.txt".into(),
        media_type: "text/plain".into(),
        part,
        parts,
        data: STANDARD.encode(data),
    }
}

#[test]
fn pieces_in_any_order_make_the_file_a_message_takes_once() {
    let mut uploads = Uploads::default();
    uploads.receive(&piece("u1", 1, 2, b"world")).unwrap();
    assert!(
        uploads.take("c1", &["u1".into()]).is_err(),
        "not whole yet, and dropped"
    );
    uploads.receive(&piece("u2", 1, 2, b"world")).unwrap();
    uploads.receive(&piece("u2", 0, 2, b"hello ")).unwrap();
    let files = uploads.take("c1", &["u2".into()]).unwrap();
    assert_eq!(
        files,
        [Upload {
            name: "notes.txt".into(),
            media_type: "text/plain".into(),
            data: b"hello world".to_vec(),
        }]
    );
    assert!(uploads.take("c1", &["u2".into()]).is_err(), "taken once");
}

#[test]
fn a_piece_that_does_not_fit_drops_its_upload() {
    let mut uploads = Uploads::default();
    uploads.receive(&piece("u1", 0, 2, b"a")).unwrap();
    assert!(uploads.receive(&piece("u1", 0, 2, b"a")).is_err(), "twice");
    assert!(uploads.take("c1", &["u1".into()]).is_err(), "dropped");
    assert!(
        uploads.receive(&piece("u2", 2, 2, b"a")).is_err(),
        "out of place"
    );
    uploads.receive(&piece("u3", 0, 2, b"a")).unwrap();
    assert!(
        uploads.receive(&piece("u3", 1, 3, b"a")).is_err(),
        "parts changed"
    );
    let mut other = piece("u4", 0, 1, b"a");
    other.session = "c2".into();
    uploads.receive(&other).unwrap();
    assert!(
        uploads.take("c1", &["u4".into()]).is_err(),
        "another session's"
    );
    for id in ["", "../x", "a b", &"x".repeat(65)] {
        assert!(uploads.receive(&piece(id, 0, 1, b"a")).is_err(), "{id:?}");
    }
    let mut broken = piece("u5", 0, 1, b"a");
    broken.data = "not base64!".into();
    assert!(uploads.receive(&broken).is_err());
}

#[test]
fn sizes_and_counts_are_capped() {
    let mut uploads = Uploads::default();
    let big = vec![0_u8; PIECE + 1];
    assert!(
        uploads.receive(&piece("u1", 0, 1, &big)).is_err(),
        "a piece too big"
    );
    let too_many = u32::try_from(MAX_FILE.div_ceil(PIECE)).unwrap() + 1;
    assert!(uploads.receive(&piece("u1", 0, too_many, b"a")).is_err());
    assert!(uploads.receive(&piece("u1", 0, 0, b"a")).is_err());
    let full = vec![1_u8; PIECE];
    // Under the most a file may be, in whole pieces.
    let parts = u32::try_from(MAX_FILE / PIECE).unwrap();
    // Two whole files, and a third that would hold more than all may.
    for id in ["a", "b"] {
        for part in 0..parts {
            uploads.receive(&piece(id, part, parts, &full)).unwrap();
        }
    }
    let third = (0..parts).try_for_each(|part| uploads.receive(&piece("c", part, parts, &full)));
    assert!(third.is_err(), "more than all may hold");
    assert_eq!(
        uploads.take("c1", &["a".into(), "b".into()]).unwrap().len(),
        2
    );

    let mut uploads = Uploads::default();
    for n in 0..MAX_FILES {
        uploads
            .receive(&piece(&format!("f{n}"), 0, 1, b"a"))
            .unwrap();
    }
    assert!(uploads.receive(&piece("one-more", 0, 1, b"a")).is_err());
}

#[test]
fn a_name_keeps_no_path_and_nothing_unprintable() {
    assert_eq!(safe_name("../../etc/passwd"), "passwd");
    assert_eq!(safe_name("C:\\Users\\me\\report.pdf"), "report.pdf");
    assert_eq!(safe_name("..\u{0}\n"), "file");
    assert_eq!(safe_name(".hidden"), "hidden");
    assert_eq!(safe_name(""), "file");
    assert_eq!(safe_name("a:b.txt"), "ab.txt");
    assert_eq!(safe_name(&"x".repeat(500)).chars().count(), 120);
}

#[test]
fn a_file_is_saved_in_a_folder_of_its_own_and_a_small_picture_goes_as_one() {
    let root = std::env::temp_dir().join(format!("vortex-uploads-{}", std::process::id()));
    let upload = Upload {
        name: "photo.png".into(),
        media_type: "image/png".into(),
        data: vec![1, 2, 3],
    };
    assert!(upload.is_picture());
    let path = upload.save(&root, "u1").unwrap();
    assert_eq!(path, root.join("u1").join("photo.png"));
    assert_eq!(std::fs::read(&path).unwrap(), [1, 2, 3]);
    std::fs::remove_dir_all(&root).unwrap();
    let pdf = Upload {
        media_type: "application/pdf".into(),
        ..upload
    };
    assert!(!pdf.is_picture());
}
