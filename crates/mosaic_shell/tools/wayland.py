#!/usr/bin/env python3
"""Writes src/unix/wayland/protocol.rs from the XML files of wayland and wayland-protocols.

Only needed again when a protocol is added: run it and commit the result. The descriptions are what libwayland-client needs to
read and write messages, for the interfaces listed here; other interfaces that a message mentions are left out."""

import sys
import xml.etree.ElementTree as xml
from pathlib import Path

CORE = Path("/usr/share/wayland/wayland.xml")
MORE = Path("/usr/share/wayland-protocols")

# File, and for each interface the newest version whose events are understood.
WANTED = [
    (CORE, {
        "wl_registry": 1, "wl_callback": 1, "wl_compositor": 6, "wl_subcompositor": 1, "wl_subsurface": 1, "wl_surface": 6,
        "wl_region": 1, "wl_shm": 1, "wl_shm_pool": 1, "wl_buffer": 1, "wl_seat": 8, "wl_pointer": 8, "wl_keyboard": 8,
        "wl_touch": 8, "wl_output": 3, "wl_data_device_manager": 3, "wl_data_device": 3, "wl_data_source": 3, "wl_data_offer": 3,
    }),
    (MORE / "stable/xdg-shell/xdg-shell.xml", {"xdg_wm_base": 6, "xdg_surface": 6, "xdg_toplevel": 6}),
    (MORE / "unstable/xdg-decoration/xdg-decoration-unstable-v1.xml", {
        "zxdg_decoration_manager_v1": 1, "zxdg_toplevel_decoration_v1": 1}),
    (MORE / "stable/viewporter/viewporter.xml", {"wp_viewporter": 1, "wp_viewport": 1}),
    (MORE / "staging/fractional-scale/fractional-scale-v1.xml", {
        "wp_fractional_scale_manager_v1": 1, "wp_fractional_scale_v1": 1}),
    (MORE / "staging/cursor-shape/cursor-shape-v1.xml", {
        "wp_cursor_shape_manager_v1": 1, "wp_cursor_shape_device_v1": 1}),
    (MORE / "unstable/text-input/text-input-unstable-v3.xml", {"zwp_text_input_manager_v3": 1, "zwp_text_input_v3": 1}),
    (MORE / "stable/tablet/tablet-v2.xml", {
        "zwp_tablet_manager_v2": 1, "zwp_tablet_seat_v2": 1, "zwp_tablet_v2": 1, "zwp_tablet_tool_v2": 1, "zwp_tablet_pad_v2": 1,
        "zwp_tablet_pad_group_v2": 1, "zwp_tablet_pad_ring_v2": 1, "zwp_tablet_pad_strip_v2": 1}),
    (MORE / "staging/xdg-activation/xdg-activation-v1.xml", {"xdg_activation_v1": 1, "xdg_activation_token_v1": 1}),
    (MORE / "unstable/xdg-foreign/xdg-foreign-unstable-v2.xml", {"zxdg_exporter_v2": 1, "zxdg_exported_v2": 1}),
    (MORE / "unstable/primary-selection/primary-selection-unstable-v1.xml", {
        "zwp_primary_selection_device_manager_v1": 1, "zwp_primary_selection_device_v1": 1, "zwp_primary_selection_offer_v1": 1,
        "zwp_primary_selection_source_v1": 1}),
]

KINDS = {"int": "i", "uint": "u", "fixed": "f", "string": "s", "object": "o", "new_id": "n", "array": "a", "fd": "h"}


def message(node, known):
    """The signature and the interfaces of the arguments, as wayland-scanner makes them."""
    since = node.get("since", "1")
    signature = since if since != "1" else ""
    types = []
    for arg in node.findall("arg"):
        kind, interface = arg.get("type"), arg.get("interface")
        if kind == "new_id" and interface is None:
            # The one request that can make anything: its name and version are arguments too.
            signature += "sun"
            types += ["NONE", "NONE", "NONE"]
            continue
        signature += ("?" if arg.get("allow-null") == "true" else "") + KINDS[kind]
        types.append(f"&{interface.upper()}" if interface in known else "NONE")
    return signature, types


def main():
    known = {name for _, interfaces in WANTED for name in interfaces}
    out = [
        "//! What libwayland-client needs to know about the protocols: names, signatures and types of messages.",
        "//!",
        "//! Written by `tools/wayland.py` from the XML files of wayland and wayland-protocols, which are under the MIT license.",
        "",
        "#![allow(dead_code)]",
        "",
        "use super::ffi::{Interface, Message, NONE};",
        "",
    ]
    for path, interfaces in WANTED:
        root = xml.parse(path).getroot()
        for node in root.findall("interface"):
            name = node.get("name")
            if name not in interfaces:
                continue
            version = min(interfaces[name], int(node.get("version")))
            assert version == interfaces[name], f"{path} is too old for {name}"
            upper = name.upper()
            for direction, tag in [("REQUESTS", "request"), ("EVENTS", "event")]:
                messages = [m for m in node.findall(tag) if int(m.get("since", "1")) <= version]
                out.append(f"static {upper}_{direction}: [Message; {len(messages)}] = [")
                for m in messages:
                    signature, types = message(m, known)
                    out.append(f'    Message::new(c"{m.get("name")}", c"{signature}", &[{", ".join(types)}]),')
                out.append("];")
            out.append(f"/// `{name}`, version {version}.")
            out.append(f'pub(super) static {upper}: Interface = Interface::new(c"{name}", {version}, &{upper}_REQUESTS, &{upper}_EVENTS);')
            out.append(f"/// Numbers of the messages of `{name}`.")
            out.append(f"pub(super) mod {name} {{")
            for tag in ["request", "event"]:
                for i, m in enumerate(node.findall(tag)):
                    if int(m.get("since", "1")) > version:
                        continue
                    prefix = "" if tag == "request" else "ON_"
                    out.append(f"    pub const {prefix}{m.get('name').upper()}: u32 = {i};")
            out.append("}")
            out.append("")
    target = Path(__file__).parent.parent / "src/unix/wayland/protocol.rs"
    target.write_text("\n".join(out).rstrip() + "\n")
    print(f"wrote {target}", file=sys.stderr)


main()
