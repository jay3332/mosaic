//! `tools/build.py`, with something that only stands in for Cargo.
#![cfg(unix)]

use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};

/// Writes its features to where Cargo puts the library, whatever they are. Then it waits until another one has done so too, but not for ever.
const CARGO: &str = r#"#!/bin/sh
for part; do [ "$before" = --features ] && features=$part; before=$part; done
folder=$CARGO_TARGET_DIR/any-target/quick
mkdir -p "$folder"
echo "$features" > "$folder/libmosaic_rt.a"
touch "$CARGO_TARGET_DIR/$features.done"
for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do
  [ "$(ls "$CARGO_TARGET_DIR" | grep -c done)" = 2 ] && break
  sleep 0.1
done
"#;

#[test]
fn two_builds_at_the_same_time_get_their_own_library() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("two_builds");
    _ = fs::remove_dir_all(&folder);
    let (tools, compiled) = (folder.join("tools"), folder.join("compiled"));
    fs::create_dir_all(&tools).unwrap();
    fs::create_dir_all(&compiled).unwrap();
    let cargo = tools.join("cargo");
    fs::write(&cargo, CARGO).unwrap();
    fs::set_permissions(&cargo, Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", tools.display(), std::env::var("PATH").unwrap());
    let builds = ["one", "other"].map(|features| {
        let out = folder.join(features);
        let build = Command::new("python3")
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tools/build.py"))
            .arg(&out)
            .args(["--optimize", "develop", "--target", "any-target"])
            .args(["--features", features])
            .env("PATH", &path)
            .env("CARGO_TARGET_DIR", &compiled)
            .stdout(Stdio::null())
            .spawn()
            .expect("Python runs");
        (features, out, build)
    });
    for (features, out, mut build) in builds {
        assert!(build.wait().unwrap().success());
        assert_eq!(fs::read_to_string(out).unwrap().trim(), features);
    }
}
