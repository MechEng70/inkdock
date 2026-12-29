# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later

"""Sends the message of the kernel or of udev when a USB device changes."""

import os
import socket
import sys

NETLINK_KOBJECT_UEVENT = 15
s = socket.socket(socket.AF_NETLINK, socket.SOCK_DGRAM, NETLINK_KOBJECT_UEVENT)
message = b"add@/devices/usb3/3-2\0ACTION=add\0SUBSYSTEM=usb\0"
GROUPS = {"kernel": 1, "udev": 2}
s.sendto(message, (os.getpid(), GROUPS[sys.argv[1]]))
