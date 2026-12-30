# Test files

`steps.webm` has 20 pictures of 160 × 90 pixels, ten in a second, and a tone of 440 Hz. `silent.webm` has the same without the tone. Each picture is gray: the brightness of the
first is 20, and of each one after it 10 more. They were made with GStreamer 1.20 from a file `steps.yuv` that has these pictures as I420:

```sh
python3 -c "
import sys
for n in range(20): sys.stdout.buffer.write(bytes([20 + 10 * n]) * 14400 + bytes([128]) * 7200)" > steps.yuv
gst-launch-1.0 filesrc location=steps.yuv ! rawvideoparse width=160 height=90 format=i420 framerate=10/1 ! videoconvert \
  ! vp8enc target-bitrate=100000 keyframe-max-dist=8 ! queue ! webmmux name=m ! filesink location=steps.webm \
  audiotestsrc num-buffers=96 samplesperbuffer=1000 freq=440 ! audio/x-raw,rate=48000,channels=1 ! audioconvert ! vorbisenc quality=0 ! queue ! m.
```
