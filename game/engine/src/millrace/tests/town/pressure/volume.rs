//! Real ENOSPC on a new 8 MiB tmpfs, visible only to this test's children.
//! The file written to consume space has an independent hard bound too.
use super::*;
use std::io::Read as _;
use std::os::unix::fs::MetadataExt;

const WORK: &str = "millrace::tests::town::pressure::volume::disposable_volume_child";
const VOLUME: &str = "AXENSTAX_TEST_PRIVATE_VOLUME";
const FINISHED: &str = "private volume checks complete";
const MOUNT: &str = r#"
mount --types tmpfs --options size=8M,nodev,nosuid,noexec,mode=0700 axenstax-test "$1"
export TMPDIR="$1"
shift
exec "$@"
"#;

#[test]
#[ignore = "unprivileged Linux user and mount namespaces, see docs/testing/storage-pressure.md"]
fn town_on_full_storage() {
    let mut random = [0; 16];
    getrandom::fill(&mut random).unwrap();
    // Use an exclusive mount point with a simple, unescaped mountinfo name.
    let dir = Path::new("/tmp").join(format!("axenstax-volume-{}", hex::encode(random)));
    fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    let status = Command::new("unshare")
        .args([
            "--user",
            "--map-root-user",
            "--mount",
            "--propagation",
            "private",
        ])
        .args(["sh", "-ec", MOUNT, "test-volume"])
        .arg(&dir)
        .arg(env::current_exe().unwrap())
        .args([
            "--exact",
            WORK,
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env_clear()
        .env(VOLUME, &dir)
        .output();
    // The parent should never see a single file in this directory.
    fs::remove_dir(dir).unwrap();
    let out = status.expect("start unshare without elevated privileges");
    let stdout = String::from_utf8_lossy(&out.stdout);
    println!("{stdout}");
    assert!(
        out.status.success() && stdout.contains(FINISHED),
        "private mount rehearsal failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn private_mount(mount: &Path) {
    let path = mount.to_str().unwrap();
    assert!(path.starts_with("/tmp/axenstax-volume-"));
    assert_eq!(mount.canonicalize().unwrap(), mount);
    let mounts = fs::read_to_string("/proc/self/mountinfo").unwrap();
    assert!(mounts.lines().any(|row| {
        row.split_whitespace().nth(4) == Some(path)
            && row.contains(" - tmpfs axenstax-test ")
            && row.contains("size=8192k")
    }));
}

#[test]
#[ignore = "private worker for town_on_full_storage"]
fn disposable_volume_child() {
    let Some(dir) = env::var_os(VOLUME) else {
        return;
    };
    let mount = Path::new(&dir);
    private_mount(mount);
    assert_eq!(env::temp_dir(), mount);
    assert!(fs::read_dir(mount).unwrap().next().is_none());
    rehearse(&["full-manifest", "full-section", "full-record"]);
    assert!(fs::read_dir(mount).unwrap().next().is_none());
    println!("{FINISHED}");
}

/// What a save says when it cannot write `path`. Only the undo manifest is written under its own name.
pub(super) fn refusal(path: &Path, why: &std::io::Error) -> String {
    let staged = if path.ends_with("manifest") { "" } else { ".tmp" };
    format!("write {}{staged}: {why}", path.display())
}

pub(super) fn fail_save(h: &TestHost, step: &str) {
    let cwd = env::current_dir().unwrap();
    private_mount(cwd.parent().unwrap());
    let mut fill = fs::File::create_new("space-probe").unwrap();
    let page = fill.metadata().unwrap().blksize();
    // A fixed maximum, even if a future change breaks the mount check.
    let err = std::io::copy(&mut std::io::repeat(0).take(9 * 1024 * 1024), &mut fill).unwrap_err();
    assert_eq!(err.raw_os_error(), Some(libc::ENOSPC));
    let full = fill.metadata().unwrap().len();
    assert!(full > 0 && full <= 8 * 1024 * 1024);
    // Before world.dat the journal and both new sections occupy pages.
    // Keep room for at most one section in the middle case, in either order.
    let first = (WIRE_LEN as u64).div_ceil(page);
    let second = (FREE_LEN as u64).div_ceil(page);
    let (pages, paths) = match step {
        "full-manifest" => (0, vec![PathBuf::from(".save-preparing/manifest")]),
        "full-section" => (
            1 + first.max(second),
            vec![section(INSIDE), section(OUTSIDE)],
        ),
        "full-record" => (1 + first + second, vec![PathBuf::from("world.dat")]),
        _ => unreachable!(),
    };
    fill.set_len(full - pages * page).unwrap();
    let error = h.server.try_save().unwrap_err();
    let why = std::io::Error::from_raw_os_error(libc::ENOSPC);
    assert!(
        paths.iter().any(|p| {
            let path = save::world_dir(FOLDER).join(p);
            error == refusal(&path, &why)
        }),
        "{step}: {error}"
    );
    drop(fill);
    fs::remove_file("space-probe").unwrap();
}
