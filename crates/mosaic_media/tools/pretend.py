#!/usr/bin/env python3
"""Records a tone from systems that only pretend to have a microphone: `python3 pretend.py <test program of the library>`.

Each of PulseAudio, PipeWire and ALSA is started or set up in a folder of its own, without any device of this computer: no module for hardware is loaded, and
programs in it can't reach the real servers.
"""

import math
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path

TEST = "record::tests::a_tone_of_a_system"

PIPEWIRE = """
context.properties = { core.daemon = true core.name = pretends support.dbus = false default.clock.rate = 48000 }
context.spa-libs = { audio.convert.* = audioconvert/libspa-audioconvert audiotestsrc = audiotestsrc/libspa-audiotestsrc support.* = support/libspa-support }
context.modules = [
  { name = libpipewire-module-protocol-native }
  { name = libpipewire-module-spa-node-factory }
  { name = libpipewire-module-client-node }
  { name = libpipewire-module-adapter }
  { name = libpipewire-module-link-factory }
  { name = libpipewire-module-access }
]
context.objects = [
  { factory = spa-node-factory args = { factory.name = support.node.driver node.name = clock node.driver = true priority.driver = 8000 node.group = pipewire.dummy } }
  { factory = adapter args = { factory.name = audiotestsrc node.name = tone node.driver = true priority.driver = 9000 media.class = Audio/Source audio.position = [ MONO ] node.param.Props = { live = true freq = 440 volume = 0.5 } } }
]
"""

ALSA = """
pcm.!default {
  type plug
  slave { pcm filed rate 48000 channels 1 format S16_LE }
}
pcm.filed { type file file /dev/null infile "FOLDER/tone.raw" format raw slave.pcm { type null } }
"""


def environment(folder):
    """Nothing here leads to the servers of whoever runs this."""
    config = folder / "client.conf"
    config.write_text("autospawn = no\n")
    kept = {key: os.environ[key] for key in ("PATH", "LD_LIBRARY_PATH") if key in os.environ}
    return kept | {
        "HOME": str(folder),
        "XDG_RUNTIME_DIR": str(folder),
        "XDG_CONFIG_HOME": str(folder),
        "PIPEWIRE_RUNTIME_DIR": str(folder),
        "PULSE_CLIENTCONFIG": str(config),
        "PULSE_SERVER": f"unix:{folder}/server",
        "ALSA_CONFIG_PATH": str(folder / "asound.conf"),
        "MOSAIC_PRETENDS": "1",
    }


def record(program, env, meanwhile=None):
    run = subprocess.Popen([program, "--ignored", "--exact", TEST, "--nocapture"], env=env)
    while run.poll() is None:
        if meanwhile:
            meanwhile()
        time.sleep(0.1)
    return run.returncode == 0


def main():
    program = str(Path(sys.argv[1]).resolve())
    works = True
    for name in ("pulse", "pipewire", "alsa"):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            env = environment(folder)
            # Without devices for the servers' tests: ALSA has none at all.
            (folder / "asound.conf").write_text("")
            server, meanwhile = None, None
            if name == "pulse":
                modules = [f"module-native-protocol-unix socket={folder}/server auth-anonymous=1", "module-sine-source frequency=440"]
                flags = ["-n", "--daemonize=no", "--use-pid-file=no", "--disable-shm=yes", "--exit-idle-time=-1"]
                server = ["pulseaudio", *flags, *(part for module in modules for part in ("-L", module))]
            elif name == "pipewire":
                (folder / "pretends.conf").write_text(PIPEWIRE)
                server = ["pipewire", "-c", str(folder / "pretends.conf")]
                env["PIPEWIRE_REMOTE"] = "pretends"

                is_linked = []

                # Whoever manages sessions would do this.
                def meanwhile():
                    def ask(*command):
                        return subprocess.run(command, env=env, capture_output=True, text=True).stdout

                    nodes = [part.split(",")[0] for part in ask("pw-cli", "ls", "Node").split("\tid ")[1:] if "media.class" in part]
                    if len(nodes) < 2 or is_linked:
                        return
                    form = "{ mediaType: audio, mediaSubtype: raw, format: F32P, rate: 48000, channels: 1, position: [ MONO ] }"
                    for node, way in zip(nodes, ("Output", "Input")):
                        ask("pw-cli", "s", node, "PortConfig", f"{{ direction: {way}, mode: dsp, format: {form} }}")
                    ends = [ask("pw-link", kind).split() for kind in ("-o", "-i")]
                    if all(ends):
                        is_linked.append(True)
                        ask("pw-link", ends[0][0], ends[1][-1])

            else:
                wave = (int(12000 * math.sin(i * 440 * math.tau / 48000)) for i in range(48000 * 5))
                (folder / "tone.raw").write_bytes(b"".join(struct.pack("<h", x) for x in wave))
                (folder / "asound.conf").write_text(ALSA.replace("FOLDER", str(folder)))
            if server and not shutil.which(server[0]):
                print(f"{name}: isn't here")
                continue
            runs = subprocess.Popen(server, env=env) if server else None
            time.sleep(1 if runs else 0)
            is_right = record(program, env, meanwhile)
            if runs:
                runs.terminate()
                runs.wait()
            print(f"{name}: {'ok' if is_right else 'FAILED'}")
            works &= is_right
    sys.exit(not works)


main()
