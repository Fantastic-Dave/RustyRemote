#!/bin/bash
# Installs the app on a running emulator, points it at the stand-in servers, and touches its way around.
set -x; P=io.github.fantasticdave.rustyremote; mkdir -p shots
python3 tests/stand-in.py q 200 >/dev/null 2>&1 & Q=$!; python3 tests/stand-in.py t 20 >/dev/null 2>&1 & T=$!; trap 'kill $Q $T' EXIT
adb shell settings put global hide_error_dialogs 1; adb root; sleep 3; timeout 60 adb wait-for-device; adb install -r out/*-x86_64.apk
shot() { adb exec-out screencap -p > shots/$1.png; }
adb shell am start -W -n $P/.MainActivity; sleep 6; shot 0-empty; adb shell am force-stop $P
U=$(adb shell stat -c %U /data/data/$P | tr -d '\r'); echo '{"profiles":[{"id":1,"name":"Seedbox","host":"10.0.2.2","port":8080,"user":"a","pass":"b"},{"id":2,"name":"NAS","kind":"Transmission","host":"10.0.2.2","port":9091}],"active":1}' > s.json; adb push s.json /data/local/tmp/s.json
adb shell "mkdir -p /data/data/$P/files; cp /data/local/tmp/s.json /data/data/$P/files/settings.json; chown $U:$U /data/data/$P/files/settings.json; restorecon -R /data/data/$P/files"
adb shell am start -W -n $P/.MainActivity; sleep 8; shot 1-list
W=$(adb shell wm size | grep -oE '[0-9]+x' | tail -1 | tr -d x); D=$(adb shell wm density | grep -oE '[0-9]+' | tail -1); H=$(adb shell wm size | grep -oE 'x[0-9]+' | tail -1 | tr -d x); dp() { echo $(($1 * D / 160)); }
adb shell input tap $(dp 150) $(dp 200); sleep 3; shot 2-torrent; adb shell input keyevent BACK; sleep 2; shot 3-back
adb shell input tap $((W - $(dp 32))) $((H - $(dp 77))); sleep 2; shot 3-plus; adb shell input keyevent BACK; sleep 2
Y=104; [ $(adb shell getprop ro.build.version.sdk | tr -d '\r') -ge 35 ] && Y=130; adb shell input tap $(dp 100) $(dp $Y); sleep 2; adb shell input text debian; sleep 3; shot 4-typing; for k in SPACE 1 4; do adb shell input keyevent KEYCODE_$k; done; sleep 2; shot 4-typing-more; adb shell input keyevent BACK; sleep 1; adb shell input keyevent BACK; sleep 1
adb shell am start -a android.intent.action.VIEW -d "'magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Test'" $P; sleep 4; shot 5-magnet; adb shell input keyevent BACK; sleep 1
adb shell cmd uimode night yes; sleep 3; shot 6-night; adb shell settings put system user_rotation 1; adb shell settings put system accelerometer_rotation 0; sleep 4; shot 7-wide; adb shell settings put system user_rotation 0; sleep 3
adb shell am start -W -n $P/.MainActivity; sleep 3; front() { adb shell dumpsys window | grep -E 'mCurrentFocus' | grep -q $P || { echo "the app isn't in front"; exit 1; }; }; front
adb shell dumpsys meminfo $P | grep -E 'TOTAL|Native Heap|Graphics|\.so|EGL|GL' ; A=$(adb shell "cat /proc/\$(pidof $P)/stat" | awk '{print $14+$15}'); sleep 20; B=$(adb shell "cat /proc/\$(pidof $P)/stat" | awk '{print $14+$15}'); echo "CPU over 20 s on the screen: $((B - A)) hundredths of a second"
# Where it went, and what was on the screen, for when that number is odd.
threads() { adb shell "for t in /proc/\$(pidof $P)/task/*; do echo \$(cat \$t/comm) \$(cut -d' ' -f14,15 \$t/stat | tr ' ' '+'); done" | sort -t+ -k2 -n | tail -5; }
threads; sleep 20; threads; C=$(adb shell "cat /proc/\$(pidof $P)/stat" | awk '{print $14+$15}'); echo "CPU over the next 20 s: $((C - B)) hundredths of a second"; shot 8-measured; [ -n "$SHOW" ] && { echo PICTURE; base64 -w0 shots/8-measured.png; echo; }
front; kill $Q; sleep 14; front; shot 9-lost; python3 tests/stand-in.py q 200 >/dev/null 2>&1 & Q=$!; sleep 34; front; shot 9-regained
adb shell input keyevent HOME; sleep 3; A=$(adb shell "cat /proc/\$(pidof $P)/stat" | awk '{print $14+$15}'); sleep 20; B=$(adb shell "cat /proc/\$(pidof $P)/stat" | awk '{print $14+$15}'); echo "CPU over 20 s in the background: $((B - A)) hundredths of a second"
adb shell am start -W -n $P/.MainActivity; sleep 3; shot 8-again
for L in 1 2 3; do adb shell am force-stop $P; sed "s/\"active\":1/\"active\":1,\"layout\":$L,\"palette\":$L,\"by_server\":false/" s.json > l.json; adb push l.json /data/local/tmp/l.json; adb shell "cp /data/local/tmp/l.json /data/data/$P/files/settings.json; chown $U:$U /data/data/$P/files/settings.json"; adb shell am start -W -n $P/.MainActivity; sleep 5; shot layout-$L; done
adb logcat -d | grep -E 'RustyRemote|AndroidRuntime|DEBUG|FATAL' | tail -40; adb shell ls -la /data/data/$P/files; adb shell cat /data/data/$P/files/crash.txt && exit 1
adb shell pidof $P || { echo "it isn't running"; exit 1; }
