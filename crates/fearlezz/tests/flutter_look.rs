//! The helper `fearlezz setup sync` writes for the flutter-look piece lists every still it
//! takes, also while `flutter test` runs several test files at once, each in a process of its
//! own. The helper runs as it was written, by the Dart of the shell, over small stand ins for
//! the parts of Flutter it draws with.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use std::path::Path;
use std::process::{Child, Command, Output, Stdio};

use common::Repo;

/// How many stills each writer takes.
const STILLS: usize = 500;

/// What the helper uses of Flutter, drawing one byte per still. `dart:ui` exists only inside
/// Flutter, so the helper's one import of it leads here as well.
const FLUTTER: &str = "
import 'dart:typed_data';

enum ImageByteFormat { png }

class Image {
  Future<ByteData?> toByteData({ImageByteFormat? format}) async => ByteData(1);
  void dispose() {}
}

abstract class RenderObject {}

class RenderRepaintBoundary extends RenderObject {
  Future<Image> toImage({double pixelRatio = 1}) async => Image();
}

class Context {
  RenderObject? findRenderObject() => RenderRepaintBoundary();
}

class GlobalKey {
  Context? get currentContext => Context();
}

class Widget {}

class RepaintBoundary extends Widget {
  RepaintBoundary({GlobalKey? key, Widget? child});
}

class WidgetTester {
  Future<T?> runAsync<T>(Future<T> Function() work) => work();
}
";

/// Takes the stills `<name>-0` and on, once the file `go` is there, so that writers overlap.
/// It ends by itself when `go` never comes, so a test that failed leaves none behind.
const WRITER: &str = "
import 'dart:io';
import 'package:app/fearlezz_look.dart';
import 'package:flutter_test/flutter_test.dart';

Future<void> main(List<String> args) async {
  File('ready-${args[0]}').createSync();
  final waited = Stopwatch()..start();
  while (!File('go').existsSync()) {
    if (waited.elapsed > const Duration(seconds: 60)) throw 'no go';
    sleep(const Duration(milliseconds: 1));
  }
  for (var i = 0; i < int.parse(args[1]); i++) {
    await still(WidgetTester(), '${args[0]}-$i');
  }
}
";

/// A project with the helper as `setup sync` writes it, ready for plain Dart to run.
fn app() -> Repo {
    let repo = Repo::new("use = [\"flutter-look\"]\n", &[("writer.dart", WRITER)]);
    let out = repo.fz(&["setup", "sync"]);
    assert!(out.ok, "{}", out.stderr);
    let helper = std::fs::read_to_string(repo.path("look_test/fearlezz_look.dart")).unwrap();
    let ui = "import 'dart:ui' as ui;";
    assert!(helper.contains(ui), "{helper}");
    repo.write(
        "app/fearlezz_look.dart",
        &helper.replace(ui, "import 'package:flutter/ui.dart' as ui;"),
    );
    repo.write("flutter/ui.dart", FLUTTER);
    for part in ["flutter/rendering.dart", "flutter/widgets.dart"] {
        repo.write(part, "export 'ui.dart';\n");
    }
    repo.write(
        "flutter_test/flutter_test.dart",
        "export 'package:flutter/ui.dart' show WidgetTester;\n",
    );
    let packages = ["app", "flutter", "flutter_test"].map(|name| {
        format!(
            r#"{{"name":"{name}","rootUri":"../{name}/","packageUri":"./","languageVersion":"3.10"}}"#
        )
    });
    repo.write(
        ".dart_tool/package_config.json",
        &format!(
            r#"{{"configVersion":2,"packages":[{}]}}"#,
            packages.join(",")
        ),
    );
    repo
}

/// Starts a process that takes `stills` stills of `name` into `out`.
fn writer(repo: &Repo, name: &str, stills: usize, out: &Path) -> Child {
    Command::new("dart")
        .args(["writer.dart", name, &stills.to_string()])
        .current_dir(&repo.root)
        .env("FEARLEZZ_OUT", out)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("dart, which devenv.nix puts in the shell")
}

fn ended(writer: Child) -> Output {
    writer.wait_with_output().unwrap()
}

#[test]
fn stills_taken_by_two_processes_at_once_are_all_listed() {
    let repo = app();
    let out = repo.path("out");
    let names = ["a", "b"];
    let mut writers = names.map(|name| writer(&repo, name, STILLS, &out));
    while !names
        .iter()
        .all(|name| repo.path(&format!("ready-{name}")).exists())
    {
        // One that ended early would leave the other waiting for good.
        for writer in &mut writers {
            assert!(writer.try_wait().unwrap().is_none(), "a writer never began");
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    repo.write("go", "");
    for writer in writers {
        let done = ended(writer);
        assert!(
            done.status.success(),
            "{}",
            String::from_utf8_lossy(&done.stderr)
        );
    }

    let listed = std::fs::read_to_string(out.join("proof.jsonl")).unwrap();
    let mut lines: Vec<&str> = listed.lines().collect();
    let mut stills: Vec<String> = names
        .iter()
        .flat_map(|name| (0..STILLS).map(move |i| format!("{name}-{i}")))
        .map(|id| format!(r#"{{"kind":"still","file":"{id}.png","id":"{id}"}}"#))
        .collect();
    lines.sort_unstable();
    stills.sort_unstable();
    assert_eq!(
        lines.len(),
        stills.len(),
        "stills without a line of their own"
    );
    assert_eq!(lines, stills);
    assert!(listed.ends_with('\n'), "the last line is whole");
}

#[test]
fn a_still_that_cannot_be_listed_fails_its_test() {
    let repo = app();
    let out = repo.path("out");
    // A folder in its place: the picture can be written, its line cannot.
    std::fs::create_dir_all(out.join("proof.jsonl")).unwrap();
    repo.write("go", "");
    let done = ended(writer(&repo, "a", 1, &out));
    assert!(out.join("a-0.png").exists());
    assert!(!done.status.success());
    let said = String::from_utf8_lossy(&done.stderr);
    assert!(said.contains("proof.jsonl"), "{said}");
}
