"""Temporary USB mode selection for Garmin watches advertising A1050."""
import contextlib
import struct
import time

import usb.core
import usb.util

HEADER = struct.Struct("<B3xH2xI")


def exchange(device):
    interface = device.get_active_configuration()[0, 0]
    endpoints = {(ep.bmAttributes & 3, ep.bEndpointAddress >> 7): ep for ep in interface}
    out, bulk, interrupt = (endpoints[k] for k in [(2, 0), (2, 1), (3, 1)])

    def send(layer, code, data=b""):
        out.write(HEADER.pack(layer, code, len(data)) + data, 3000)

    channel = interrupt

    def wait(layer, code, seconds=5):
        nonlocal channel
        deadline = time.monotonic() + seconds
        buffer = bytearray()
        while time.monotonic() < deadline:
            try:
                chunk = channel.read(65536 if channel is bulk else channel.wMaxPacketSize, 500)
            except usb.core.USBTimeoutError:
                channel = interrupt
                continue
            if not chunk:
                channel = interrupt
                continue
            buffer.extend(chunk)
            while len(buffer) >= HEADER.size:
                kind, pid, length = HEADER.unpack_from(buffer)
                if length > 65536:
                    raise ValueError("Invalid Garmin packet")
                end = HEADER.size + length
                if len(buffer) < end:
                    break
                payload = bytes(buffer[HEADER.size:end])
                del buffer[:end]
                if (kind, pid) == (0, 2):
                    channel = bulk
                if (kind, pid) == (layer, code):
                    return payload
        return None

    for _ in range(3):
        send(0, 5)
        if wait(0, 6, 1) is not None:
            break
    else:
        raise TimeoutError("Garmin session did not start")
    send(20, 8843)
    if any((wait(20, 8843) or b"")[:1]):
        raise RuntimeError("Unlock the watch to allow transfer")
    send(20, 254)
    capabilities = wait(20, 253)
    if not capabilities or (b"A", 1050) not in struct.iter_unpack("<cH", capabilities):
        raise RuntimeError("Watch did not advertise A1050")
    send(20, 1071, b"\0")
    time.sleep(1)


def switch(bus, address):
    device = usb.core.find(idVendor=0x091e, idProduct=3, bus=bus, address=address)
    if device is None:
        raise RuntimeError("Watch disconnected")
    bound = device.is_kernel_driver_active(0)
    if bound:
        device.detach_kernel_driver(0)
    try:
        usb.util.claim_interface(device, 0)
        exchange(device)
    finally:
        with contextlib.suppress(usb.core.USBError):
            usb.util.release_interface(device, 0)
            if bound:
                device.attach_kernel_driver(0)
        usb.util.dispose_resources(device)
