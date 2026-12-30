//! `space`: things in space, and flat views beside them.

use super::{Entry, error};

pub const ENTRIES: &[Entry] = &[
    error(
        "space.argument",
        "A thing in space doesn't take this",
        "Things in space are placed by `at` and turned by `turn`, `tilt` and `roll`. They have no size, no space around them and no events of the pointer, because no layout knows them. A `Mesh` is as large as its `shape`, and looks as its `material` says.",
        r#"
import std.scene3d.{Mesh, Scene3D}

component Ball {
  Scene3D(label: "A ball") {
    Mesh(.sphere(radius: 1), offset_x: 40px)
  }
}
"#,
        r#"
import std.scene3d.{Mesh, Scene3D}
import std.num.{float3}

component Ball {
  Scene3D(label: "A ball") {
    Mesh(.sphere(radius: 1), at: float3(2, 0, 0))
  }
}
"#,
    ),
    error(
        "space.flat",
        "A flat view stands among things in space",
        "Texts, buttons and other views with a box in the window have no place in space. Put them beside the scene, or after it in a `Box` around both, so that they are seen in front of it.",
        r#"
import std.scene3d.{Mesh, Scene3D}

component Cube {
  Scene3D(label: "A cube") {
    Mesh(.box(width: 1, height: 1, depth: 1))
    "One meter wide"
  }
}
"#,
        r#"
import std.scene3d.{Mesh, Scene3D}

component Cube {
  Box {
    Scene3D(label: "A cube") {
      Mesh(.box(width: 1, height: 1, depth: 1))
    }
    "One meter wide"
  }
}
"#,
    ),
    error(
        "space.mixed",
        "The component is both a thing and a flat view",
        "A component is what its root view is, and that decides where it can stand. So all branches show things in space, or all show flat views. A `Scene3D` around the things makes them a flat view.",
        r#"
import std.scene3d.{Mesh}

component Cube {
  property is_ready: bool
  if is_ready {
    Mesh(.box(width: 1, height: 1, depth: 1))
  } else {
    "One moment"
  }
}
"#,
        r#"
import std.scene3d.{Mesh, Scene3D}

component Cube {
  property is_ready: bool
  if is_ready {
    Scene3D(label: "A cube") {
      Mesh(.box(width: 1, height: 1, depth: 1))
    }
  } else {
    "One moment"
  }
}
"#,
    ),
    error(
        "space.outside",
        "A thing in space stands among flat views",
        "Only a camera sees a `Mesh`, a `Group` or a component that shows one. Put them into a `Scene3D`, which has a camera and light. A property that takes them has the type `ScenePart`.",
        r#"
import std.scene3d.{Mesh}

component Cube {
  Column {
    "A cube"
    Mesh(.box(width: 1, height: 1, depth: 1))
  }
}
"#,
        r#"
import std.scene3d.{Mesh, Scene3D}

component Cube {
  Column {
    "A cube"
    Scene3D(label: "It is white") {
      Mesh(.box(width: 1, height: 1, depth: 1))
    }
  }
}
"#,
    ),
];
