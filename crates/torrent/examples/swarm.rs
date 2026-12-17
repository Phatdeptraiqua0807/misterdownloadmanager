//! A small torrent swarm on this computer, for trying the app's torrent downloads and taking
//! their pictures without the internet: a few seeders (each with its own upload limit) of a
//! generated multi-file torrent, and a tracker that hands them to whoever announces. Writes
//! `<out>/Open Movie Night.torrent`, then seeds until stopped.
//!
//!   cargo run --release -p mdm-torrent --example swarm -- target/swarm [size MB] [seeders] [port] [lsd|-] [piece KB] [files]
//!
//! The app leaves out trackers on this computer (#40), so for the app add `lsd`: the seeders
//! then answer Local Service Discovery, and the app finds them that way (Torrent settings'
//! local peers on). Without it they talk to nothing but the tracker, and everything stays on
//! loopback (127.0.0.1). With `lsd` the seeders listen on the computer's network addresses, which
//! LSD names (so Windows Firewall asks about this program once). Pieces are 1 MiB unless
//! `piece KB` says otherwise (smaller ones make the list's progress, counted in whole pieces,
//! finer for measuring speeds). Two swarms of different sizes are two different torrents.
//! `files` (in a folder of its own): that many small files (1 to 300 bytes, in 40 folders)
//! instead of the five, for a torrent of thousands of files.
//!
//! Two variables for the torrent features' tests: `MDM_SWARM_ENCRYPTION` (`off`, `prefer` or
//! `require`; default prefer) is the seeders' protocol encryption (#2654), and
//! `MDM_SWARM_WEB_SEEDS` (addresses, comma-separated) the torrent's web seeds (#2155, its
//! `url-list`): `mdm-labserver --files <out>/data` serves the files for one at
//! `http://127.0.0.1:8090/files/`. A third, `MDM_SWARM_OWN_ADDRESSES=1` (without `lsd`), puts
//! each seeder on a loopback address of its own (127.0.0.1, 127.0.0.2, ...): the app counts
//! other seeds by address (discussion #2746), so seeders sharing 127.0.0.1 count once. Windows
//! and Linux answer on all of 127.0.0.0/8; macOS only on the addresses given to its `lo0`.

use std::io::Write;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::time::Duration;

use mdm_torrent::{Config, Phase, Source, Torrents, librqbit};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const NAME: &str = "Open Movie Night";

#[tokio::main(flavor = "multi_thread")]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = PathBuf::from(args.first().map_or("target/swarm", String::as_str));
    let total: u64 = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(600) << 20;
    let seeders: usize = args.get(2).and_then(|a| a.parse().ok()).unwrap_or(4);
    let port: u16 = args.get(3).and_then(|a| a.parse().ok()).unwrap_or(6969);
    let lsd = args.get(4).is_some_and(|a| a == "lsd");
    let piece: u32 = args
        .get(5)
        .and_then(|a| a.parse::<u32>().ok())
        .map_or(1 << 20, |kb| kb.max(16) << 10);
    let many: usize = args.get(6).and_then(|a| a.parse().ok()).unwrap_or(0);

    let data = out.join("data").join(NAME);
    if many > 0 {
        make_many(&data, many);
    } else {
        make_files(&data, total);
    }
    let tracker = format!("http://127.0.0.1:{port}/announce");
    let spawner = librqbit::spawn_utils::BlockingSpawner::new(4);
    let mut made = librqbit::create_torrent(
        &data,
        librqbit::CreateTorrentOptions {
            name: Some(NAME),
            trackers: vec![tracker.clone()],
            piece_length: Some(piece),
        },
        &spawner,
    )
    .await
    .expect("torrent made");
    made.meta.url_list = std::env::var("MDM_SWARM_WEB_SEEDS")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .map(str::to_owned)
        .collect();
    let encryption = match std::env::var("MDM_SWARM_ENCRYPTION").as_deref() {
        Ok("off") => mdm_torrent::Encryption::Disabled,
        Ok("require") => mdm_torrent::Encryption::Require,
        _ => mdm_torrent::Encryption::Prefer,
    };
    let own_addresses = !lsd && std::env::var("MDM_SWARM_OWN_ADDRESSES").is_ok_and(|v| v == "1");
    let torrent = made.as_bytes().expect("torrent written").to_vec();
    let file = out.join(format!("{NAME}.torrent"));
    std::fs::write(&file, &torrent).expect("torrent saved");

    // The seeders, slower and faster ones (KB/s), so their shares differ.
    let mut peers = Vec::new();
    let mut sessions = Vec::new();
    for n in 0..seeders {
        let t = Torrents::start(Config {
            dht: false,
            upnp: false,
            lsd,
            offline: !lsd,
            require_authorization: false,
            encryption,
            listen_ip: own_addresses
                .then(|| IpAddr::V4(Ipv4Addr::new(127, 0, 0, u8::try_from(n + 1).unwrap_or(254)))),
            ..Config::new(out.join(format!("seeder{n}")))
        })
        .await
        .expect("seeder started");
        t.set_upload_limit(Some([700, 450, 300, 200][n % 4] << 10));
        let hash = t
            .add(&torrent, &data, None, Vec::new(), false)
            .await
            .expect("seeding");
        while t.stats(&hash).expect("listed").phase != Phase::Finished {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        peers.push(t.listen_addr().expect("listening"));
        sessions.push(t);
    }
    println!("{}", file.display());
    // 0 seeders: only the .torrent and its files (for the app to seed them itself).
    if let Some(first) = sessions.first() {
        let meta = first
            .metadata(
                &Source::File(torrent.clone()),
                Duration::from_secs(10),
                None,
            )
            .await
            .expect("readable");
        println!(
            "{} seeders of {} ({} files, {} MB), tracker {tracker}",
            peers.len(),
            meta.info_hash,
            meta.files.len(),
            meta.total() >> 20
        );
        // For an off-screen test copy of the app (MDM_LAB_PEERS, torrents.rs).
        let list: Vec<String> = peers.iter().map(|a| a.to_string()).collect();
        println!("peers {}", list.join(","));
    } else {
        let hash = librqbit::torrent_from_bytes(&torrent)
            .expect("readable")
            .info_hash
            .as_string();
        println!("0 seeders of {hash}, tracker {tracker}");
    }
    std::io::stdout().flush().ok();
    tracker_loop(port, peers).await;
}

/// The torrent's files: one large, a smaller one, extras and two small texts. Pseudo-random
/// bytes (xorshift), so no two pieces are alike. Kept when they are already there.
fn make_files(dir: &Path, total: u64) {
    let files = [
        ("open-movie-2160p.mkv", total * 70 / 100),
        ("open-movie-1080p.mkv", total * 24 / 100),
        ("extras/making-of.mp4", total * 6 / 100),
        ("subtitles/en.srt", 48 << 10),
        ("readme.txt", 2 << 10),
    ];
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    for (name, size) in files {
        let path = dir.join(name);
        if path.metadata().is_ok_and(|m| m.len() == size) {
            continue;
        }
        std::fs::create_dir_all(path.parent().expect("in a folder")).expect("folder");
        let mut f = std::io::BufWriter::new(std::fs::File::create(&path).expect("file"));
        let mut left = size;
        let mut buf = vec![0u8; 1 << 20];
        while left > 0 {
            for c in buf.as_chunks_mut::<8>().0 {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                c.copy_from_slice(&x.to_le_bytes());
            }
            let n = left.min(buf.len() as u64) as usize;
            f.write_all(&buf[..n]).expect("written");
            left -= n as u64;
        }
    }
}

/// `n` small files, `d00/f00000.bin` and on: 1 to 300 bytes each, no two alike.
fn make_many(dir: &Path, n: usize) {
    for i in 0..n {
        let path = dir
            .join(format!("d{:02}", i % 40))
            .join(format!("f{i:05}.bin"));
        let bytes: Vec<u8> = (0..1 + (i * 37) % 300)
            .map(|j| (i.wrapping_mul(31) + j) as u8)
            .collect();
        if std::fs::read(&path).is_ok_and(|b| b == bytes) {
            continue;
        }
        std::fs::create_dir_all(path.parent().expect("in a folder")).expect("folder");
        std::fs::write(&path, bytes).expect("file");
    }
}

/// An HTTP tracker that answers every announce with all the seeders (compact peers).
async fn tracker_loop(port: u16, peers: Vec<SocketAddr>) {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .await
        .expect("tracker port free");
    let mut compact = Vec::new();
    for p in &peers {
        if let IpAddr::V4(ip) = p.ip() {
            compact.extend_from_slice(&ip.octets());
            compact.extend_from_slice(&p.port().to_be_bytes());
        }
    }
    let mut body = format!(
        "d8:completei{}e10:incompletei0e8:intervali60e5:peers{}:",
        peers.len(),
        compact.len()
    )
    .into_bytes();
    body.extend_from_slice(&compact);
    body.push(b'e');
    loop {
        let Ok((mut s, _)) = listener.accept().await else {
            continue;
        };
        let body = body.clone();
        tokio::spawn(async move {
            let mut req = [0u8; 4096];
            let _ = s.read(&mut req).await;
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = s.write_all(head.as_bytes()).await;
            let _ = s.write_all(&body).await;
        });
    }
}
