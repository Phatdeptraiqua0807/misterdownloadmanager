//! The package's format and its checks (#2698): a stopped download made on the disk as the
//! engine leaves one (its part file and resume state), exported, read and imported elsewhere;
//! packages that are cut short, name a place, carry an address that isn't the web's, or whose
//! sizes don't add up, refused with their reason and leaving nothing behind.

use super::*;

use mdm_engine::state::Validators;

const URL: &str = "http://127.0.0.1:9/files/report.bin";

/// Byte `i` of the test file.
fn byte(i: u64) -> u8 {
    (i.wrapping_mul(31) % 251) as u8
}

/// A stopped download of `size` bytes at `dir/<name>`: its part file (the bytes of each segment's
/// `[start, cursor)`, zeros elsewhere) and its resume state, as the engine leaves them.
fn stopped(dir: &Path, name: &str, size: u64, segs: &[(u64, u64, u64)]) -> Source {
    let dest = dir.join(name);
    let mut part = vec![0u8; size as usize];
    for &(start, cursor, _) in segs {
        for i in start..cursor {
            part[i as usize] = byte(i);
        }
    }
    std::fs::write(mdm_engine::naming::part_path(&dest), &part).unwrap();
    let url: url::Url = URL.parse().unwrap();
    let mut state = ResumeState::new(
        url.clone(),
        url,
        dest.clone(),
        size,
        Validators {
            etag: Some("\"v1\"".into()),
            etag_host: Some("127.0.0.1".into()),
            ..Validators::default()
        },
    );
    state.segments = segs
        .iter()
        .map(|&(start, cursor, end)| SavedSegment { start, cursor, end })
        .collect();
    state.write(&state_path(&dest)).unwrap();
    Source {
        dest,
        file_name: name.into(),
        referer: Some("https://example.org/downloads".into()),
        page: None,
        description: String::new(),
        size: Some(size),
        downloaded: segs.iter().map(|s| s.1 - s.0).sum(),
        private: Private::default(),
    }
}

/// The segments of the tests' 300 000-byte file: two parts, 78 % of it on the disk.
const SEGS: [(u64, u64, u64); 2] = [(0, 100_000, 150_000), (150_000, 284_000, 300_000)];

/// A package of `src` written to `to`.
fn exported(src: &Source, private: bool, to: &Path) {
    export(src, private, to, &Copying::default()).unwrap();
}

/// The package's description and data.
fn unpack(path: &Path) -> (Value, Vec<u8>) {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut text = Vec::new();
    zip.by_name(MANIFEST)
        .unwrap()
        .read_to_end(&mut text)
        .unwrap();
    let mut data = Vec::new();
    zip.by_name(DATA).unwrap().read_to_end(&mut data).unwrap();
    (serde_json::from_slice(&text).unwrap(), data)
}

/// A package made by hand: `manifest` and `data`, both stored (or the data in `method`).
fn pack(path: &Path, manifest: &Value, data: &[u8], method: zip::CompressionMethod) {
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file(MANIFEST, stored).unwrap();
    zip.write_all(&serde_json::to_vec(manifest).unwrap())
        .unwrap();
    zip.start_file(DATA, stored.compression_method(method))
        .unwrap();
    zip.write_all(data).unwrap();
    zip.finish().unwrap();
}

/// A good package, changed by `edit`, read back.
fn read_edited(edit: impl FnOnce(&mut Value, &mut Vec<u8>)) -> Result<Incoming, Refused> {
    let dir = tempfile::tempdir().unwrap();
    let src = stopped(dir.path(), "report.bin", 300_000, &SEGS);
    let good = dir.path().join("good.mdmpart");
    exported(&src, false, &good);
    let (mut m, mut data) = unpack(&good);
    edit(&mut m, &mut data);
    let bad = dir.path().join("bad.mdmpart");
    pack(&bad, &m, &data, zip::CompressionMethod::Stored);
    read(&bad)
}

/// The issue's steps in the package's part: a download stopped at 78 % here goes on elsewhere
/// from the same bytes and segments, under the same validators, in the folder picked there.
#[test]
fn a_stopped_download_moves_with_its_data_and_segments() {
    let here = tempfile::tempdir().unwrap();
    let there = tempfile::tempdir().unwrap();
    let src = stopped(here.path(), "report.bin", 300_000, &SEGS);
    let pkg = here.path().join(src.package_name());
    assert_eq!(src.package_name(), "report.bin.mdmpart");
    let copying = Copying::default();
    let n = export(&src, false, &pkg, &copying).unwrap();
    assert_eq!(n, 234_000, "only the bytes on the disk go");
    assert_eq!(copying.done.load(Ordering::Relaxed), 234_000);
    assert!(
        std::fs::metadata(&pkg).unwrap().len() < 240_000,
        "not the whole part file"
    );
    let inc = read(&pkg).unwrap();
    assert_eq!(inc.file_name, "report.bin");
    assert_eq!(inc.held(), 234_000);
    assert_eq!(inc.state.size, 300_000);
    assert_eq!(inc.state.validators.etag.as_deref(), Some("\"v1\""));
    assert_eq!(
        inc.state.dest,
        PathBuf::from("report.bin"),
        "no folder of the other computer"
    );
    let dest = take(&inc, there.path(), &Copying::default()).unwrap();
    assert_eq!(dest, there.path().join("report.bin"));
    let part = std::fs::read(mdm_engine::naming::part_path(&dest)).unwrap();
    assert_eq!(part.len(), 300_000);
    for &(start, cursor, _) in &SEGS {
        for i in start..cursor {
            assert_eq!(part[i as usize], byte(i), "byte {i}");
        }
    }
    let state = ResumeState::load(&state_path(&dest)).unwrap();
    assert_eq!(state.dest, dest);
    assert_eq!(state.segments, inc.state.segments);
    assert_eq!(state.url.as_str(), URL);
    let item = item(&inc, 7, dest.clone());
    assert_eq!(
        (item.status, item.downloaded, item.size),
        (Status::Stopped, 234_000, Some(300_000))
    );
    assert!(item.from_package && item.can_start());
    assert_eq!(
        item.referer.as_deref(),
        Some("https://example.org/downloads")
    );
    assert!(item.own.headers.is_empty() && item.context.cookies.is_none());
}

/// The person's place is never replaced: the name there already, its part file or its state
/// make the import take the next numbered name.
#[test]
fn an_import_never_replaces_what_is_in_the_folder() {
    let here = tempfile::tempdir().unwrap();
    let there = tempfile::tempdir().unwrap();
    let src = stopped(here.path(), "report.bin", 300_000, &SEGS);
    let pkg = here.path().join("p.mdmpart");
    exported(&src, false, &pkg);
    std::fs::write(there.path().join("report.bin"), b"the person's own file").unwrap();
    std::fs::write(
        there.path().join("report (2).bin.mdm.part"),
        b"another's part",
    )
    .unwrap();
    let inc = read(&pkg).unwrap();
    let dest = take(&inc, there.path(), &Copying::default()).unwrap();
    assert_eq!(dest, there.path().join("report (3).bin"));
    assert_eq!(
        std::fs::read(there.path().join("report.bin")).unwrap(),
        b"the person's own file"
    );
    assert_eq!(
        std::fs::read(there.path().join("report (2).bin.mdm.part")).unwrap(),
        b"another's part"
    );
}

/// Request headers and cookies hold sign-ins: left out unless ticked, and so is a sign-in in
/// an address; ticked, they go and come back with the download.
#[test]
fn headers_and_cookies_go_only_when_ticked() {
    let here = tempfile::tempdir().unwrap();
    let mut src = stopped(here.path(), "report.bin", 300_000, &SEGS);
    // A sign-in in the referrer's address (made in pieces: no secret-shaped literal here).
    src.referer = Some(["https://me", ":hunter2", "@example.org/page"].concat());
    src.private = Private {
        headers: vec![
            ("Cookie".into(), "session=s3cr3t".into()),
            ("X-Token".into(), "t0k3n".into()),
        ],
        cookies: Some("sid=c00kie".into()),
    };
    let plain = here.path().join("plain.mdmpart");
    exported(&src, false, &plain);
    let text = serde_json::to_string(&unpack(&plain).0).unwrap();
    for secret in ["s3cr3t", "t0k3n", "c00kie", "hunter2", "private", "Cookie"] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
    assert!(read(&plain).unwrap().private.is_none());
    let ticked = here.path().join("ticked.mdmpart");
    exported(&src, true, &ticked);
    let inc = read(&ticked).unwrap();
    assert_eq!(inc.private.as_ref(), Some(&src.private));
    let item = item(&inc, 1, here.path().join("x.bin"));
    assert_eq!(item.own.headers, src.private.headers);
    assert_eq!(item.context.cookies.as_deref(), Some("sid=c00kie"));
}

/// A package cut short (a copy to a USB drive pulled out too early) is refused.
#[test]
fn a_package_cut_short_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let src = stopped(dir.path(), "report.bin", 300_000, &SEGS);
    let pkg = dir.path().join("p.mdmpart");
    exported(&src, false, &pkg);
    let whole = std::fs::read(&pkg).unwrap();
    for keep in [0, 10, whole.len() / 2, whole.len() - 30] {
        std::fs::write(&pkg, &whole[..keep]).unwrap();
        assert_eq!(read(&pkg).unwrap_err(), Refused::NotPackage, "{keep} bytes");
    }
    std::fs::write(&pkg, b"{\"mdm_unfinished\": 1}").unwrap();
    assert_eq!(read(&pkg).unwrap_err(), Refused::NotPackage, "not a ZIP");
}

/// Nothing in a package names a place on this computer: a name with a folder, `..`, a drive
/// or a device in it is refused.
#[test]
fn a_name_with_a_folder_in_it_is_refused() {
    for name in [
        "../report.bin",
        "..\\..\\Startup\\run.exe",
        "C:\\Windows\\report.bin",
        "/etc/report.bin",
        "sub/report.bin",
        "..",
        "CON",
        "",
    ] {
        let got = read_edited(|m, _| m["file_name"] = name.into());
        assert_eq!(got.unwrap_err(), Refused::Name, "{name:?}");
    }
}

/// Only web and FTP addresses, as Add URL takes them for MDM's engine: a `file:` address (or
/// any other) in either of its addresses is refused.
#[test]
fn an_address_that_isnt_the_webs_is_refused() {
    for bad in [
        "file:///C:/Windows/win.ini",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567",
        "smb://server/share/report.bin",
    ] {
        for field in ["url", "final_url"] {
            let got = read_edited(|m, _| m["resume"][field] = bad.into());
            assert_eq!(got.unwrap_err(), Refused::Address, "{field} {bad}");
        }
    }
    // A referrer or a page that isn't the web's is dropped, not followed.
    let inc = read_edited(|m, _| m["referer"] = "file:///C:/x".into()).unwrap();
    assert_eq!(inc.referer, None);
}

/// Sizes that don't add up: segments outside the file, overlapping, out of order, a cursor past
/// its end, more or less data than the segments hold, a size out of range, too many segments.
#[test]
fn sizes_that_dont_add_up_are_refused() {
    type Edit = Box<dyn FnOnce(&mut Value, &mut Vec<u8>)>;
    let cases: Vec<(&str, Edit)> = vec![
        (
            "segment past the end",
            Box::new(|m, _| m["resume"]["size"] = 200_000.into()),
        ),
        (
            "overlapping",
            Box::new(|m, _| m["resume"]["segments"][1]["start"] = 140_000.into()),
        ),
        (
            "cursor past its end",
            Box::new(|m, _| m["resume"]["segments"][0]["cursor"] = 160_000.into()),
        ),
        (
            "cursor before its start",
            Box::new(|m, _| m["resume"]["segments"][1]["cursor"] = 100.into()),
        ),
        (
            "out of order",
            Box::new(|m, _| {
                let segs = m["resume"]["segments"].as_array_mut().unwrap();
                segs.swap(0, 1);
            }),
        ),
        ("less data", Box::new(|_, d| d.truncate(d.len() - 1))),
        ("more data", Box::new(|_, d| d.push(0))),
        ("no size", Box::new(|m, _| m["resume"]["size"] = 0.into())),
        (
            "too large",
            Box::new(|m, _| m["resume"]["size"] = (MAX_SIZE + 1).into()),
        ),
        (
            "too many segments",
            Box::new(|m, d| {
                let segs: Vec<Value> = (0..=MAX_SEGMENTS as u64)
                    .map(|k| {
                        serde_json::json!({"start": k * 2, "cursor": k * 2 + 1, "end": k * 2 + 2})
                    })
                    .collect();
                m["resume"]["size"] = (MAX_SEGMENTS as u64 * 2 + 2).into();
                m["resume"]["segments"] = segs.into();
                d.resize(MAX_SEGMENTS + 1, 0);
            }),
        ),
    ];
    for (what, edit) in cases {
        assert_eq!(read_edited(edit).unwrap_err(), Refused::Sizes, "{what}");
    }
}

/// Data that isn't stored (a small deflated file can stand for a huge one) is refused.
#[test]
fn data_that_isnt_stored_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let src = stopped(dir.path(), "report.bin", 300_000, &SEGS);
    let good = dir.path().join("good.mdmpart");
    exported(&src, false, &good);
    let (m, data) = unpack(&good);
    let bad = dir.path().join("deflated.mdmpart");
    pack(&bad, &m, &data, zip::CompressionMethod::Deflated);
    assert!(matches!(
        read(&bad),
        Err(Refused::Sizes | Refused::NotPackage)
    ));
}

/// A newer MDM's package says so, with its version.
#[test]
fn a_newer_package_says_which_version_made_it() {
    let got = read_edited(|m, _| {
        m["mdm_unfinished"] = 2.into();
        m["mdm_version"] = "9.0.0".into();
    });
    assert_eq!(got.unwrap_err(), Refused::Newer(Some("9.0.0".into())));
    let got = read_edited(|m, _| m["resume"]["version"] = 2.into());
    assert!(matches!(got, Err(Refused::Newer(_))));
}

/// Data changed after the export (a bad USB drive): its checksum is checked as it is written,
/// the import is refused, and nothing of it stays in the folder.
#[test]
fn damaged_data_leaves_nothing_behind() {
    let here = tempfile::tempdir().unwrap();
    let there = tempfile::tempdir().unwrap();
    let src = stopped(here.path(), "report.bin", 300_000, &SEGS);
    let pkg = here.path().join("p.mdmpart");
    exported(&src, false, &pkg);
    let inc = read(&pkg).unwrap();
    // One byte of the data, in place: the ZIP's directory still says the same.
    let mut raw = std::fs::read(&pkg).unwrap();
    let at = raw
        .windows(4)
        .position(|w| w == [byte(1000), byte(1001), byte(1002), byte(1003)])
        .expect("the data is stored as it is");
    raw[at] ^= 0xff;
    std::fs::write(&pkg, &raw).unwrap();
    assert_eq!(
        take(&inc, there.path(), &Copying::default()).unwrap_err(),
        Refused::Damaged
    );
    assert_eq!(std::fs::read_dir(there.path()).unwrap().count(), 0);
}

/// A folder that isn't there (or isn't a full path) is said, and nothing is made.
#[test]
fn a_folder_that_isnt_there_is_said() {
    let here = tempfile::tempdir().unwrap();
    let src = stopped(here.path(), "report.bin", 300_000, &SEGS);
    let pkg = here.path().join("p.mdmpart");
    exported(&src, false, &pkg);
    let inc = read(&pkg).unwrap();
    for folder in [here.path().join("gone"), PathBuf::from("relative")] {
        assert!(matches!(
            take(&inc, &folder, &Copying::default()),
            Err(Refused::Io(_))
        ));
    }
}

/// A download with nothing on the disk to go on from has nothing to export, and a stopped
/// export leaves no half package.
#[test]
fn an_export_without_its_data_or_stopped_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let src = stopped(dir.path(), "report.bin", 300_000, &SEGS);
    let pkg = dir.path().join("p.mdmpart");
    let copying = Copying::default();
    copying.stop.store(true, Ordering::Relaxed);
    assert!(export(&src, false, &pkg, &copying).is_err());
    assert!(!pkg.exists());
    let mut tmp = pkg.as_os_str().to_owned();
    tmp.push(".tmp");
    assert!(!PathBuf::from(tmp).exists());
    std::fs::remove_file(state_path(&src.dest)).unwrap();
    assert_eq!(
        export(&src, false, &pkg, &Copying::default()).unwrap_err(),
        Refused::NotResumable
    );
}

#[test]
fn segments_fit_only_inside_in_order_and_apart() {
    let seg = |start, cursor, end| SavedSegment { start, cursor, end };
    assert!(segments_fit(10, &[seg(0, 5, 5), seg(5, 5, 10)]));
    assert!(segments_fit(10, &[]));
    assert!(!segments_fit(0, &[]));
    assert!(!segments_fit(10, &[seg(0, 5, 11)]));
    assert!(!segments_fit(10, &[seg(4, 5, 4)]));
    assert!(!segments_fit(10, &[seg(0, 6, 5)]));
    assert!(!segments_fit(10, &[seg(5, 6, 10), seg(0, 1, 5)]));
    assert!(!segments_fit(10, &[seg(0, 1, 6), seg(5, 6, 10)]));
}

/// A list saved before #2698 loads as it was: no download is taken for an imported one, and
/// one that isn't writes nothing new.
#[test]
fn old_lists_load_unchanged() {
    let item = Item::new(
        1,
        URL.parse().unwrap(),
        PathBuf::from("a.bin"),
        Category::General,
    );
    let v = serde_json::to_value(&item).unwrap();
    assert!(v.get("from_package").is_none());
    let back: Item = serde_json::from_value(v).unwrap();
    assert!(!back.from_package);
    let mut marked = item;
    marked.from_package = true;
    let v = serde_json::to_value(&marked).unwrap();
    assert_eq!(v["from_package"], Value::Bool(true));
}
