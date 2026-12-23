#!/bin/bash
# End-to-end proof of the screen recording format: a nested niri shows 14 known colour patches (GTK4 fullscreen), the real `neri-shot record`
# records it, and ffprobe/ffmpeg check that the file is what WhatsApp and phones accept and that colours are within MAXDELTA of the source.
#   tools/record-colour.sh [path/to/neri-shot]       needs a Wayland session (the nested niri opens as a window), wf-recorder, ffmpeg, python3-gobject
set -u
BIN="${1:-$(cd "$(dirname "$0")/.." && pwd)/target/debug/neri-shot}"
MAXDELTA="${MAXDELTA:-4}"
T="$(mktemp -d)"; trap 'kill -TERM -- "-$NPID" 2>/dev/null; sleep 1; kill -KILL -- "-$NPID" 2>/dev/null; rm -rf "$T"' EXIT
NIRI="$HOME/.local/lib/neri-niri/current/niri"; [[ -x $NIRI ]] || NIRI="$(command -v niri)"
fail=0; ck() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; fail=1; fi; }
cat >"$T/pat.py" <<'PY'
import gi
gi.require_version('Gtk','4.0')
from gi.repository import Gtk, GLib
COLS=[(255,0,0),(0,255,0),(0,0,255),(255,255,0),(0,255,255),(255,0,255),(255,255,255),(0,0,0),(128,128,128),(16,16,16),(235,235,235),(200,120,90),(30,60,120),(250,250,250)]
def draw(a,cr,w,h):
    cw=w/len(COLS)
    for i,c in enumerate(COLS):
        cr.set_source_rgb(*(v/255 for v in c)); cr.rectangle(i*cw,0,cw+1,h); cr.fill()
def act(app):
    win=Gtk.ApplicationWindow(application=app); d=Gtk.DrawingArea(); d.set_draw_func(draw); win.set_child(d); win.fullscreen(); win.present()
    GLib.timeout_add(150, lambda: (d.queue_draw(), True)[1])
app=Gtk.Application(application_id='x.pat'); app.connect('activate',act); app.run()
PY
cat >"$T/cmp.py" <<'PY'
import sys,subprocess
COLS=[(255,0,0),(0,255,0),(0,0,255),(255,255,0),(0,255,255),(255,0,255),(255,255,255),(0,0,0),(128,128,128),(16,16,16),(235,235,235),(200,120,90),(30,60,120),(250,250,250)]
f=sys.argv[1]
w,h=map(int,subprocess.check_output(['ffprobe','-v','error','-select_streams','v','-show_entries','stream=width,height','-of','csv=p=0:s=x',f]).decode().strip().split('x'))
# decode as a player does: honour the file's colour tags
raw=subprocess.check_output(['ffmpeg','-v','error','-ss','1','-i',f,'-frames:v','1','-vf','scale=out_range=pc:out_color_matrix=bt709,format=rgb24','-f','rawvideo','-'])
mx=0
for i,c in enumerate(COLS):
    x=int((i+.5)*w/len(COLS)); o=((h//2)*w+x)*3; p=raw[o:o+3]; mx=max(mx,max(abs(a-b) for a,b in zip(p,c)))
print(mx)
PY
printf 'spawn-at-startup "python3" "%s/pat.py"\nhotkey-overlay { skip-at-startup; }\n' "$T" >"$T/niri.kdl"
mkdir -p "$T/run" "$T/cfg/neri" "$T/vid"; chmod 700 "$T/run"
echo "{\"recordDir\":\"$T/vid\",\"notify\":false}" >"$T/cfg/neri/shot.json"
setsid env XDG_RUNTIME_DIR="$T/run" WAYLAND_DISPLAY="/run/user/$(id -u)/${WAYLAND_DISPLAY##*/}" GSETTINGS_BACKEND=memory dbus-run-session -- "$NIRI" -c "$T/niri.kdl" >"$T/niri.log" 2>&1 </dev/null &
NPID=$!
for _ in $(seq 40); do [[ -S $T/run/wayland-1 ]] && break; sleep 0.5; done; sleep 5
E=(env XDG_RUNTIME_DIR="$T/run" WAYLAND_DISPLAY=wayland-1 XDG_CONFIG_HOME="$T/cfg")
"${E[@]}" "$BIN" record screen --delay 0; sleep 6; "${E[@]}" "$BIN" record stop
V="$(ls "$T"/vid/*.mp4 2>/dev/null | head -1)"
ck "a recording exists" '[[ -s $V ]]'
[[ -s $V ]] || exit 1
p() { ffprobe -v error -select_streams v -show_entries "stream=$1" -of default=nw=1:nk=1 "$V"; }
ck "codec h264"            '[[ $(p codec_name) == h264 ]]'
ck "profile High/Main"     '[[ $(p profile) == High || $(p profile) == Main ]]'
ck "pix_fmt yuv420p"       '[[ $(p pix_fmt) == yuv420p ]]'
ck "level <= 4.2"          '(( $(p level) <= 42 ))'
ck "range tv"              '[[ $(p color_range) == tv ]]'
ck "colourspace bt709"     '[[ $(p color_space) == bt709 && $(p color_transfer) == bt709 && $(p color_primaries) == bt709 ]]'
ck "even sides"            '(( $(p width) % 2 == 0 && $(p height) % 2 == 0 ))'
ck "faststart (moov before mdat)" '[[ $(grep -abo -m1 -E "moov|mdat" "$V" | head -1 | cut -d: -f2) == moov ]]'
D="$(python3 -I "$T/cmp.py" "$V")"; echo "max colour delta (0..255): $D"
ck "colours within $MAXDELTA" '(( D <= MAXDELTA ))'
if command -v ffmpeg >/dev/null; then
  S="$(ls "$T"/vid/*-share.mp4 2>/dev/null | head -1)"
  if [[ -z $S ]]; then
    "${E[@]}" "$BIN" share "$V" 2>/dev/null; S="$(ls "$T"/vid/*-share.mp4 2>/dev/null | head -1)"
  fi
  ck "share copy exists" '[[ -s $S ]]'
  [[ -s $S ]] && ck "share copy <= 16 MB, yuv420p" '(( $(stat -c %s "$S") <= 16*1024*1024 )) && [[ $(ffprobe -v error -select_streams v -show_entries stream=pix_fmt -of default=nw=1:nk=1 "$S") == yuv420p ]]'
fi
ffprobe -v error -show_entries stream=codec_name,profile,level,pix_fmt,color_range,color_space,width,height -of default=nw=1 "$V"
exit $fail
