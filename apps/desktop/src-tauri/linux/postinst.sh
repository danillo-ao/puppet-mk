#!/bin/sh
# Apply the udev rule now, so input works without a reboot (a re-login may still be needed).
modprobe uinput 2>/dev/null || true
udevadm control --reload-rules 2>/dev/null || true
udevadm trigger --subsystem-match=input --subsystem-match=misc 2>/dev/null || true
exit 0
