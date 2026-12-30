"""Makes chair.glb, a small model with names for tests: python3 -I crates/mosaic_3d/tests/chair.py

It is 1 wide, 2 high and 1 deep, and stands on the ground. `Seat` and `Leg` are boxes, and `Back` is one in `Seat` that turns around its lower
edge. `Lean` turns the back by 90 degrees to the rear in 1 s, `Hop` lifts all of it by 1 and lets it down again in 2 s, and `Slide` moves it by 2
to the right in 1 s.
"""

import json
import math
import pathlib
import struct

data = b""
views, accessors = [], []


def add(rows, kind, code="f", target=None):
    """An accessor for rows of numbers."""
    global data
    data += b"\0" * (-len(data) % 4)
    width = len(rows[0])
    packed = b"".join(struct.pack(f"<{width}{code}", *row) for row in rows)
    view = {"buffer": 0, "byteOffset": len(data), "byteLength": len(packed)}
    if target:
        view["target"] = target
    data += packed
    views.append(view)
    accessor = {
        "bufferView": len(views) - 1,
        "componentType": {"f": 5126, "H": 5123}[code],
        "count": len(rows),
        "type": kind,
    }
    if kind in ("VEC3", "SCALAR") and code == "f":
        accessor["min"] = [min(r[i] for r in rows) for i in range(width)]
        accessor["max"] = [max(r[i] for r in rows) for i in range(width)]
    accessors.append(accessor)
    return len(accessors) - 1


def box(low, high, material):
    places, normals, corners = [], [], []
    for axis in range(3):
        for side in (0, 1):
            u, v = (axis + 1) % 3, (axis + 2) % 3
            first = len(places)
            for a, b in ((0, 0), (1, 0), (1, 1), (0, 1)):
                place = [0.0] * 3
                place[axis] = (low, high)[side][axis]
                place[u] = (low, high)[a][u]
                place[v] = (low, high)[b][v]
                places.append(place)
                normals.append([(2.0 * side - 1.0) if i == axis else 0.0 for i in range(3)])
            order = (0, 1, 2, 0, 2, 3) if side else (0, 2, 1, 0, 3, 2)
            corners += [[first + i] for i in order]
    return {
        "primitives": [
            {
                "attributes": {
                    "POSITION": add(places, "VEC3", target=34962),
                    "NORMAL": add(normals, "VEC3", target=34962),
                },
                "indices": add(corners, "SCALAR", "H", 34963),
                "material": material,
            }
        ]
    }


def clip(name, node, path, times, values):
    kind = {"rotation": "VEC4", "translation": "VEC3"}[path]
    sampler = {
        "input": add([[t] for t in times], "SCALAR"),
        "output": add(values, kind),
        "interpolation": "LINEAR",
    }
    channel = {"sampler": 0, "target": {"node": node, "path": path}}
    return {"name": name, "samplers": [sampler], "channels": [channel]}


def paint(name, color):
    return {
        "name": name,
        "pbrMetallicRoughness": {
            "baseColorFactor": color + [1.0],
            "metallicFactor": 0.0,
            "roughnessFactor": 0.8,
        },
    }


half = math.sin(math.radians(45))
gltf = {
    "asset": {"version": "2.0"},
    "scene": 0,
    "scenes": [{"nodes": [0]}],
    "nodes": [
        {"name": "Chair", "children": [1, 3]},
        {"name": "Seat", "mesh": 0, "translation": [0.0, 1.0, 0.0], "children": [2]},
        {"name": "Back", "mesh": 1, "translation": [0.0, 0.0, -0.4]},
        {"name": "Leg", "mesh": 2},
    ],
    "materials": [paint("Fabric", [1.0, 0.0, 0.0]), paint("Wood", [0.0, 0.0, 1.0])],
    "meshes": [
        box([-0.5, -0.2, -0.5], [0.5, 0.0, 0.5], 0),
        box([-0.5, 0.0, -0.1], [0.5, 1.0, 0.1], 0),
        box([-0.1, 0.0, -0.1], [0.1, 0.8, 0.1], 1),
    ],
    "animations": [
        clip("Lean", 2, "rotation", [0.0, 1.0], [[0.0, 0.0, 0.0, 1.0], [-half, 0.0, 0.0, half]]),
        clip("Hop", 0, "translation", [0.0, 1.0, 2.0], [[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.0]]),
        clip("Slide", 0, "translation", [0.0, 1.0], [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0]]),
    ],
}
data += b"\0" * (-len(data) % 4)
gltf |= {"bufferViews": views, "accessors": accessors, "buffers": [{"byteLength": len(data)}]}
text = json.dumps(gltf, separators=(",", ":")).encode()
text += b" " * (-len(text) % 4)
whole = struct.pack("<III", 0x46546C67, 2, 12 + 8 + len(text) + 8 + len(data))
whole += struct.pack("<II", len(text), 0x4E4F534A) + text
whole += struct.pack("<II", len(data), 0x004E4942) + data
pathlib.Path(__file__).with_name("chair.glb").write_bytes(whole)
